//! Copies of the website. Every visitor gets a fresh one, so what the first one bought
//! is not in the cart of the second one.

use crate::config::Config;
use crate::web::{self, Server};
use crate::{path, r#static};
use futures_util::StreamExt;
use futures_util::future::join_all;
use futures_util::stream::FuturesUnordered;
use pacenote::engine::Page;
use pacenote::{Error, Result, js};
use regex::Regex;
use std::collections::VecDeque;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, Command};
use tokio::sync::{OnceCell, watch};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout};
use tokio_util::sync::CancellationToken;
use url::Url;

/// How many seconds a site may need until it answers
const PATIENCE: u64 = 60;
/// Copies get their ports from here: the first one, and how many there are
const PORTS: (u16, usize) = (20_000, 12_000);
static TAKEN: LazyLock<Regex> = LazyLock::new(|| js::re("EADDRINUSE|in use", "i"));
static ADDRESS: LazyLock<Regex> = LazyLock::new(|| js::re(r"^\/|^https?:", ""));

fn lock<T>(x: &Mutex<T>) -> MutexGuard<'_, T> {
    x.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The website and all its copies. A cheap handle: clones share the same copies.
#[derive(Clone)]
pub struct App {
    pub config: Arc<Config>,
    state: Arc<State>,
}

#[derive(Default)]
struct State {
    /// the next copies. They start while others are in use, so nobody has to wait for them
    spare: Mutex<VecDeque<JoinHandle<Result<Started>>>>,
    /// the one that all visitors share
    one: OnceCell<Result<Arc<Started>>>,
    /// those in use
    all: Mutex<Vec<Weak<Started>>>,
    closed: CancellationToken,
}

impl Drop for State {
    fn drop(&mut self) {
        self.closed.cancel();
    }
}

/// A site that nobody has used yet. It is stopped when it is dropped, but only `stop` waits until it is gone.
pub struct Copy {
    pub url: String,
    /// nothing if all visitors share this one
    own: Option<Arc<Started>>,
}

impl App {
    pub fn new(config: Config) -> App {
        App { config: Arc::new(config), state: Arc::default() }
    }

    /// The address of a site that nobody has used yet. Give it back with `copy.stop().await`.
    pub async fn take(&self) -> Result<Copy> {
        let c = &self.config;
        if !c.site.is_empty() || !c.folder.is_empty() || (c.keep && !c.serve.is_empty()) {
            let url = if c.site.is_empty() { self.shared().await?.url.clone() } else { c.site.clone() };
            if !c.reset.is_empty() {
                self.put_back(&url).await.map_err(|e| Error::new(format!(r#""reset" did not work: {e}"#)))?;
            }
            return Ok(Copy { url, own: None });
        }
        if c.serve.is_empty() {
            return Err(Error::new("There is no site to visit."));
        }
        let spare = lock(&self.state.spare).pop_front();
        let own = match spare {
            Some(next) => next.await.map_err(|e| Error::new(e.to_string()))??,
            None => self.copy().await?,
        };
        let own = Arc::new(own);
        self.watch_over(&own);
        let mut spare = lock(&self.state.spare);
        if spare.len() < 2 && !self.state.closed.is_cancelled() {
            spare.push_back(tokio::spawn(self.copy()));
        }
        Ok(Copy { url: own.url.clone(), own: Some(own) })
    }

    /// Stops everything that was started.
    pub async fn close(&self) {
        self.state.closed.cancel();
        let spare: Vec<_> = lock(&self.state.spare).drain(..).collect();
        for next in join_all(spare).await.into_iter().flatten().flatten() {
            next.stop().await;
        }
        let all: Vec<_> = lock(&self.state.all).drain(..).filter_map(|one| one.upgrade()).collect();
        join_all(all.iter().map(|one| one.stop())).await;
    }

    fn copy(&self) -> impl Future<Output = Result<Started>> + Send + 'static {
        start_copy(self.config.clone(), self.state.closed.clone())
    }

    fn watch_over(&self, one: &Arc<Started>) {
        let mut all = lock(&self.state.all);
        all.retain(|one| one.strong_count() > 0);
        all.push(Arc::downgrade(one));
    }

    /// Files are the same for everybody. What visitors change stays in their own browser.
    async fn shared(&self) -> Result<Arc<Started>> {
        let start = || async {
            let folder = &self.config.folder;
            let one = if folder.is_empty() {
                self.copy().await?
            } else {
                let server = r#static::host(Path::new(folder)).await?;
                Started { url: server.url.clone(), what: What::Files(server) }
            };
            let one = Arc::new(one);
            self.watch_over(&one);
            Ok(one)
        };
        self.state.one.get_or_init(start).await.clone()
    }

    /// Puts the site back to the start, with a path to open or a command to run.
    async fn put_back(&self, site: &str) -> Result<()> {
        let reset = &self.config.reset;
        if ADDRESS.is_match(reset) {
            let status = web::visit(&Url::parse(site)?.join(reset)?, true).await?;
            return if (200..300).contains(&status) { Ok(()) } else { Err(Error::new(format!("{reset} answered {status}"))) };
        }
        let run = Run::start(reset, &self.config.cwd, ("SITE", site));
        let code = run.gone().await.unwrap_or_default();
        run.stop().await;
        if code == 0 {
            return Ok(());
        }
        let log = run.log().await;
        Err(Error::new(if log.is_empty() { format!("exit code {code}") } else { log }))
    }
}

impl Copy {
    /// Stops it, unless all visitors share this one.
    pub async fn stop(self) {
        if let Some(own) = self.own {
            own.stop().await;
        }
    }
}

/// A site that we have started
struct Started {
    url: String,
    what: What,
}

enum What {
    Program(Run),
    Files(Server),
}

impl Started {
    async fn stop(&self) {
        match &self.what {
            What::Program(run) => run.stop().await,
            What::Files(server) => server.close(),
        }
    }
}

/// A port for the next copy. We count up from somewhere, and do not ask the system for one: between the question and the start
/// of the copy it would give the same port to another run of Unsnag, and one of the two would take the copy of the other for its own.
pub async fn free_port() -> Result<u16> {
    static NEXT: LazyLock<AtomicUsize> = LazyLock::new(|| AtomicUsize::new(RandomState::new().build_hasher().finish() as usize % PORTS.1));
    for _ in 0..PORTS.1 {
        let at = ("127.0.0.1", PORTS.0 + (NEXT.fetch_add(1, Ordering::Relaxed) % PORTS.1) as u16);
        // The door first, and only then the question whether somebody answers. On a Mac somebody who listens on all addresses leaves
        // 127.0.0.1 free, and a program that starts at this very moment inherits our door and keeps it open.
        let free = TcpListener::bind(at).await.is_ok();
        if free && !matches!(timeout(Duration::from_millis(250), TcpStream::connect(at)).await, Ok(Ok(_))) {
            return Ok(at.1);
        }
    }
    Err(Error::new("There is no free port on this computer."))
}

async fn start_copy(config: Arc<Config>, closed: CancellationToken) -> Result<Started> {
    // Another program can still be faster and take the port. Then we simply try again with the next one.
    let mut again = true;
    loop {
        let port = free_port().await?.to_string();
        let run = Run::start(&config.serve.replace("{port}", &port), &config.cwd, ("PORT", &port));
        let url = format!("http://127.0.0.1:{port}");
        let came = tokio::select! {
            came = ready(&url, &run) => came,
            () = closed.cancelled() => Err(Error::new("The site is closed.")),
        };
        let Err(e) = came else { return Ok(Started { url, what: What::Program(run) }) };
        run.stop().await;
        if !again || !TAKEN.is_match(&e.to_string()) {
            return Err(e);
        }
        again = false;
    }
}

/// Waits until the copy answers.
async fn ready(url: &str, run: &Run) -> Result<()> {
    let at = Url::parse(url)?;
    let end = Instant::now() + Duration::from_secs(PATIENCE);
    loop {
        let up = matches!(timeout(Duration::from_secs(5), web::visit(&at, false)).await, Ok(Ok(_)));
        // If ours has ended, it was somebody else who has answered.
        let over = run.ended.borrow().is_some();
        if up && !over {
            return Ok(());
        }
        let why = match () {
            () if over => "The site stopped right after its start.".to_string(),
            () if Instant::now() > end => {
                format!("The site did not answer on {url} within {PATIENCE} seconds. Does it use {{port}} or PORT?")
            }
            () => {
                sleep(Duration::from_millis(25)).await;
                continue;
            }
        };
        return Err(Error::new(format!("{why}\n{}", run.log().await)));
    }
}

/// Something that was started in a shell. All of it can be stopped again, also what it has started by itself.
struct Run {
    /// the number of the process, and of the group that everything it starts belongs to
    group: Option<i32>,
    /// the end of what it has said
    log: Arc<Mutex<Vec<u8>>>,
    /// everything it has said is in the log
    heard: CancellationToken,
    /// the exit code as soon as it has ended, or nothing instead of it if a signal has ended it
    ended: watch::Receiver<Option<Option<i32>>>,
    watcher: Mutex<Option<Child>>,
    over: AtomicBool,
}

impl Run {
    fn start(command: &str, cwd: &Path, (name, value): (&str, &str)) -> Run {
        let mut run = shell(command);
        run.current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // A key that the GitHub Action was given for Unsnag is not for the website under test, nor for the packages it uses.
        if let Some(key) = std::env::var_os("UNSNAG_KEEPS").filter(|key| !key.is_empty()) {
            run.env_remove(key);
        }
        run.env_remove("UNSNAG_KEEPS").env(name, value);
        let (tell, ended) = watch::channel(None);
        let (log, heard) = (Arc::new(Mutex::new(Vec::new())), CancellationToken::new());
        let mut group = None;
        match run.spawn() {
            Ok(mut child) => {
                group = child.id().and_then(|id| i32::try_from(id).ok()).filter(|id| *id > 1);
                let (out, err, log, heard) = (child.stdout.take(), child.stderr.take(), log.clone(), heard.clone());
                tokio::spawn(async move {
                    tokio::join!(listen(out, &log), listen(err, &log));
                    heard.cancel();
                });
                tokio::spawn(async move { tell.send_replace(Some(child.wait().await.ok().and_then(|end| end.code()))) });
            }
            Err(e) => {
                let why = if cwd.is_dir() { e.to_string() } else { format!("There is no folder {}.", path::resolve("", cwd).display()) };
                lock(&log).extend(why.bytes());
                heard.cancel();
                tell.send_replace(Some(Some(-1)));
            }
        }
        Run { watcher: Mutex::new(group.and_then(watcher)), group, log, heard, ended, over: AtomicBool::new(false) }
    }

    /// What it has said last
    async fn log(&self) -> String {
        // The end of a program can be known before its last words are.
        let _ = timeout(Duration::from_millis(200), self.heard.cancelled()).await;
        let text = String::from_utf8_lossy(&lock(&self.log)).into_owned();
        js::trim(js::slice(&text, js::len(&text).saturating_sub(4000), usize::MAX)).to_string()
    }

    /// Waits for its end and returns the exit code, or nothing if a signal has ended it.
    async fn gone(&self) -> Option<i32> {
        self.ended.clone().wait_for(Option::is_some).await.ok().and_then(|code| code.flatten())
    }

    /// Asks it to end, and after a moment it has to.
    async fn stop(&self) {
        self.signal(false);
        let _ = timeout(Duration::from_millis(1500), self.gone()).await;
        self.end();
    }

    fn end(&self) {
        self.signal(true);
        self.over.store(true, Ordering::Relaxed);
        if let Some(mut watcher) = lock(&self.watcher).take() {
            let _ = watcher.start_kill();
        }
    }

    fn signal(&self, hard: bool) {
        let Some(group) = self.group.filter(|_| !self.over.load(Ordering::Relaxed)) else { return };
        #[cfg(unix)]
        // SAFETY: this only sends a signal, and only to the group that was made for this command.
        unsafe {
            libc::kill(-group, if hard { libc::SIGKILL } else { libc::SIGTERM });
        }
        #[cfg(windows)]
        if hard {
            let _ = std::process::Command::new("taskkill").args(["/pid", &group.to_string(), "/t", "/f"]).output();
        }
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(unix)]
fn shell(command: &str) -> Command {
    let mut run = Command::new("/bin/sh");
    run.args(["-c", command]).process_group(0);
    run
}

#[cfg(windows)]
fn shell(command: &str) -> Command {
    let mut run = Command::new("cmd.exe");
    run.raw_arg(format!("/d /s /c \"{command}\""));
    run
}

/// Keeps the end of what a program says.
async fn listen(from: Option<impl AsyncRead + Unpin>, log: &Mutex<Vec<u8>>) {
    let Some(mut from) = from else { return };
    let mut piece = vec![0; 8192];
    while let Ok(n @ 1..) = from.read(&mut piece).await {
        let mut log = lock(log);
        log.extend_from_slice(&piece[..n]);
        let old = log.len().saturating_sub(16_000);
        log.drain(..old);
    }
}

/// Nothing that was started may stay behind, no matter how Unsnag ends. So a tiny shell waits next to it,
/// with a line to us. When we are gone, the line breaks, and it stops everything that was started.
#[cfg(unix)]
fn watcher(group: i32) -> Option<Child> {
    let mut run = Command::new("/bin/sh");
    // Without the usual `--` before the number: the shell of Debian and Ubuntu does not know it here.
    run.args(["-c", r#"trap "" HUP; read -r _; kill -9 "-$GROUP""#, "unsnag-watch"]).process_group(0);
    run.env_clear().env("PATH", std::env::var_os("PATH").unwrap_or_default()).env("GROUP", group.to_string());
    run.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
}

#[cfg(windows)]
fn watcher(_group: i32) -> Option<Child> {
    None
}

/// Where visitors may go: this website, and others that belong to it. On copies they press everything,
/// and nobody wants that to happen to a stranger's website.
pub fn realm(site: &str, hosts: &[String]) -> Vec<String> {
    let own = ["localhost", "127.0.0.1", "[::1]"].map(String::from).to_vec();
    let name = Url::parse(site).ok().and_then(|url| url.host_str().map(String::from)).unwrap_or_else(|| site.to_string());
    let mut all = if own.contains(&name) { own } else { vec![name] };
    all.extend_from_slice(hosts);
    all
}

/// Brings a new visitor through the door: whatever has to be done before the site can be used, such as a login.
pub async fn enter(page: &Page, site: &str, code: &str) -> Result<()> {
    if code.is_empty() {
        return Ok(());
    }
    page.goto(site).await?;
    let done = page.eval(&format!("(async () => {{ {code} }})()")).await;
    done.map(drop).map_err(|e| Error::new(format!(r#""enter" did not work: {e}"#)))
}

/// Runs jobs side by side, at most `n` at once, and keeps their order. The first error ends all of them.
pub async fn side_by_side<T, F: Future<Output = Result<T>>>(jobs: impl IntoIterator<Item = F>, n: usize) -> Result<Vec<T>> {
    let mut jobs: VecDeque<_> = jobs.into_iter().enumerate().collect();
    let (mut busy, mut done) = (FuturesUnordered::new(), Vec::with_capacity(jobs.len()));
    loop {
        while busy.len() < n.max(1)
            && let Some((i, job)) = jobs.pop_front()
        {
            busy.push(numbered(i, job));
        }
        match busy.next().await {
            Some(one) => done.push(one?),
            None => break,
        }
    }
    done.sort_by_key(|(i, _)| *i);
    Ok(done.into_iter().map(|(_, one)| one).collect())
}

async fn numbered<T>(i: usize, job: impl Future<Output = Result<T>>) -> Result<(usize, T)> {
    Ok((i, job.await?))
}
