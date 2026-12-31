//! The command `unsnag`. Results go to stdout, everything else to stderr.

use crate::app::App;
use crate::apply::apply;
use crate::args::{Given, Known, parse};
use crate::config::{Config, Read, Task, complete, load_config};
use crate::improve::{Check, Event, On, Options, Outcome, Tried, check, improve};
use crate::init::{self, draft, written};
use crate::patch::{Fix, Patch, build, checked, same};
use crate::report::{Files, block, briefly, cut, few, money, near, odds, percent, relative, resolve, save, state, state_of_check, time};
use crate::scan::{Finding, Quick, Scan, UNCLEAR, scan};
use crate::source::{Source, guess, source, try_out};
use crate::{action, json, mcp, proxy, setup, shop};
use indexmap::IndexMap;
use pacenote::ai::{fast, strong, usable};
use pacenote::engine::{Browser, Engine, Launch, Say};
use pacenote::setup::Ask;
use pacenote::types::Spent;
use pacenote::{Error, js};
use serde_json::{Map, Value, json};
use std::fs;
use std::io::{IsTerminal, Write, stderr, stdin, stdout};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;
use tokio_util::sync::CancellationToken;

fn help() -> String {
    format!(
        r#"Unsnag, a website that fixes itself for AI agents

  unsnag scan <site>      what AI agents cannot make sense of. Free, without an AI, takes seconds
  unsnag init <site>      an AI writes down what people do on your site, and proves every task once
  unsnag                  all of it: AI agents try, what stops them gets fixed, new ones try again
  unsnag check            only tries. Says when something does not work any more
  unsnag serve [site]     shows the site with the fixes in it. No file is changed
  unsnag apply <folder>   writes the fixes into HTML files. Only shows them without --write
  unsnag build            makes unsnag.js again after you have changed unsnag.patch.json by hand
  unsnag demo             all of it on a small shop, to see what happens
  unsnag mcp              for Claude Code, Codex, Cursor and other AI programs that build websites
  unsnag setup            connects Unsnag with these programs on this computer. Only some: unsnag setup codex

<site> is an address, a folder with finished files, or the command that starts your site,
in quotes: "npm run dev -- --port {{port}}". Without it, unsnag.json says which site it is.

Options
  --task <name>          only the tasks with this in their name
  --tries <n>            tries per task                          (3)
  --rounds <n>           how often the fixes may be improved     (3)
  --parallel <n>         visitors at the same time               (6)
  --max-cost <dollars>   starts no new round when this is used up
  --fresh                forgets the fixes from last time
  --model <name>         the AI that visits                      ({fast})
  --fixer <name>         the AI that writes the fixes            ({strong})
  --judge <name>         the AI that reads the results           ({strong})
                         also openai:<model>, gemini:<model>, openrouter:<model>, ollama:<model>, custom:<model>
  --also <names>         more AIs that visit before and after, to see if the fixes help them too
  --browser <name>       lightpanda (default) or chrome
  --live                 allows a public website. Buttons that pay, delete or send are left alone

  --count <n>            init: how many tasks to think of        (12)
  --pages <n>            init, scan: how many pages to look at   (8, 12)
  --max <n>              scan: exit code 1 if more things than that are unclear
  --min <percent>        check: exit code 1 if fewer tasks than that work
  --bare                 scan, check: without the fixes
  --fix                  check: looks for new fixes at once if something does not work any more
  --port <n>             serve: where to show the site           (4400)
  --write                apply: really does it
  --print                setup: only shows how to do it by hand
  --remove               setup: takes it out again
  --npx                  setup: the programs start it with npx, not from where it is now

  --config <file>        unsnag.json
  --patch <file>         unsnag.patch.json
  --yes                  does not ask before it goes on
  --json                 prints the result as JSON
  --quiet                prints only the result

Exit codes: 0 done, 1 check or scan found something, 2 it could not be done"#,
        fast = fast(),
        strong = strong()
    )
}

const OPTIONS: &[Known] = &[
    ("task", "t", true),
    ("tries", "", true),
    ("rounds", "", true),
    ("parallel", "p", true),
    ("max-cost", "", true),
    ("fresh", "", false),
    ("model", "m", true),
    ("fixer", "", true),
    ("judge", "", true),
    ("also", "", true),
    ("browser", "b", true),
    ("live", "", false),
    ("count", "", true),
    ("pages", "", true),
    ("max", "", true),
    ("min", "", true),
    ("bare", "", false),
    ("fix", "", false),
    ("port", "", true),
    ("write", "w", false),
    ("print", "", false),
    ("remove", "", false),
    ("npx", "", false),
    ("config", "c", true),
    ("patch", "", true),
    ("yes", "y", false),
    ("json", "", false),
    ("quiet", "q", false),
    ("help", "h", false),
    ("version", "v", false),
];
/// The last two are not for people: what the GitHub Action does, and the shop of the demo.
const WORDS: [&str; 13] =
    ["scan", "init", "run", "check", "serve", "apply", "build", "demo", "mcp", "setup", "help", "action", "demo-shop"];
const SCHEMA: &str = "https://raw.githubusercontent.com/Danadev25L/unsnag/v2/schema.json";

/// Why it ends early
enum Stop {
    /// something is wrong with what was typed in
    Usage(String),
    Broken(Error),
}

type Done<T> = Result<T, Stop>;

impl<E: Into<Error>> From<E> for Stop {
    fn from(e: E) -> Stop {
        Stop::Broken(e.into())
    }
}

fn usage<T>(text: impl Into<String>) -> Done<T> {
    Err(Stop::Usage(text.into()))
}

fn broken<T>(text: impl Into<String>) -> Done<T> {
    Err(Stop::Broken(Error::new(text)))
}

// ------------------------------------------------------------- what people see

// Whoever reads the output may leave before the end. That is no reason to stop.
fn put_err(t: &str) {
    _ = stderr().write_all(t.as_bytes());
}
fn say(t: &str) {
    put_err(&format!("{t}\n"));
}
pub(crate) fn print(t: &str) {
    _ = writeln!(stdout(), "{t}");
}

fn paint(shown: bool, n: u8, t: &str) -> String {
    let plain = !shown || std::env::var("NO_COLOR").is_ok_and(|v| !v.is_empty());
    if plain { t.to_string() } else { format!("\x1b[{n}m{t}\x1b[0m") }
}
/// Colours for stderr
fn color(n: u8, t: &str) -> String {
    paint(stderr().is_terminal(), n, t)
}
/// Colours for stdout
fn ink(n: u8, t: &str) -> String {
    paint(stdout().is_terminal(), n, t)
}
fn dim(t: &str) -> String {
    color(2, t)
}

/// `text.padEnd(n)`
fn pad(s: &str, n: usize) -> String {
    format!("{s}{}", " ".repeat(n.saturating_sub(js::len(s))))
}

/// `Tasks`, from `tasks`
fn capital(s: &str) -> String {
    let mut signs = s.chars();
    signs.next().map(|c| c.to_uppercase().chain(signs).collect()).unwrap_or_default()
}

/// How many signs fit into a line of the terminal
fn columns() -> usize {
    #[cfg(unix)]
    if stdout().is_terminal() {
        // SAFETY: the call only fills in this struct, and all zeros are a valid one.
        let size = unsafe {
            let mut size: libc::winsize = std::mem::zeroed();
            libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size);
            size
        };
        if size.ws_col > 0 {
            return size.ws_col.into();
        }
    }
    120
}

fn person() -> bool {
    stdin().is_terminal() && stderr().is_terminal()
}

/// Is a question open? Then Ctrl+C ends everything at once.
static ASKING: AtomicBool = AtomicBool::new(false);

async fn question(text: &str) -> String {
    put_err(text);
    ASKING.store(true, Ordering::SeqCst);
    let line = tokio::task::spawn_blocking(|| {
        let mut line = String::new();
        stdin().read_line(&mut line).ok().filter(|n| *n > 0).map(|_| line)
    });
    let Ok(Some(line)) = line.await else {
        say(&color(31, "Aborted with Ctrl+D"));
        std::process::exit(2)
    };
    ASKING.store(false, Ordering::SeqCst);
    js::trim(&line).to_string()
}

/// Nobody wants to answer.
fn leave() -> ! {
    say("");
    std::process::exit(130)
}

async fn agrees(text: &str, v: &Given) -> bool {
    v.has("yes") || person() && matches!(question(&format!("{text} [Y/n] ")).await.to_lowercase().as_str(), "" | "y" | "yes")
}

fn cost(spent: &Spent, ms: u64) -> String {
    let price = if spent.cost > 0.0 { format!(", {}", money(spent.cost)) } else { String::new() };
    format!("{}{price}, {}", few(spent.calls as usize, "AI call", ""), time(ms))
}

fn since(t0: Instant) -> u64 {
    t0.elapsed().as_millis() as u64
}

/// Tells what happens while it happens. Lines only grow to the right, so it reads the same in a terminal and in a log.
#[derive(Default)]
struct Lines {
    /// has the last line not ended yet?
    open: bool,
}

impl Lines {
    fn begin(&mut self, t: &str) {
        put_err(&format!("{}{t}", if self.open { "\n" } else { "" }));
        self.open = true;
    }
    fn end(&mut self, t: &str) {
        say(t);
        self.open = false;
    }
    fn line(&mut self, t: &str) {
        self.begin("");
        self.end(t);
    }

    fn hear(&mut self, e: Event) {
        let name = |s: &str| format!("{} ", pad(&capital(s), 9));
        let mark = |ok: bool| if ok { color(32, "✓") } else { color(31, "✕") };
        match e {
            Event::Note(text) => self.line(&dim(&text)),
            Event::Looked { pages } => {
                self.line(&dim(&format!("Looked at {}: {}", few(pages.len(), "page", ""), cut(&pages.join(" "), 90))))
            }
            Event::Drafted { tasks, again: true } => {
                let them = if tasks.len() == 1 { "it" } else { "them" };
                self.line(&format!("{} corrected. Trying {them} again.", few(tasks.len(), "task", "")));
            }
            Event::Drafted { tasks, .. } => self.line(&format!("{} written down. Trying each of them.", few(tasks.len(), "task", ""))),
            Event::Tried { task, ok, why } => {
                let why = if why.is_empty() { why } else { dim(&format!(": {}", cut(&js::spaced(&why), 110))) };
                self.line(&format!("  {} {task}{why}", mark(ok)));
            }
            Event::Tour { phase, .. } => self.begin(&name(&phase)),
            Event::Visit { ok, .. } => {
                if !self.open {
                    self.begin(&name(" "));
                }
                put_err(&mark(ok));
            }
            Event::Toured { ok, tries, steps, .. } => {
                self.end(&format!(" {ok} of {tries}{}", dim(&format!(", {}", few(steps, "step", "")))))
            }
            Event::Probing { .. } => self.begin(&dim("Pressing what was not clear, on copies of the pages… ")),
            Event::Probed { controls } => self.end(&dim(&few(controls, "thing", ""))),
            Event::Writing { pages } => self.begin(&dim(&format!("Writing fixes for {} of pages… ", few(pages.len(), "kind", "")))),
            Event::Checked { fixes, notes, .. } => {
                let wrong =
                    if notes.is_empty() { ", all fine".into() } else { format!(", {} wrong with them", few(notes.len(), "thing", "")) };
                self.end(&dim(&format!("{}{wrong}", few(fixes, "fix", "fixes"))));
            }
            Event::Repairing { .. } => self.begin(&dim("Repairing them… ")),
            Event::Round { kept, .. } => self.line(&dim(if kept {
                "That is better, so these fixes are kept."
            } else {
                "That is not better, so the fixes before stay."
            })),
            Event::Safe { pages: 0, .. } => {}
            Event::Safe { pages, axe, .. } => self.line(&dim(&format!(
                "{} look the same as before. Accessibility errors on them: {} → {}",
                few(pages, "page", ""),
                axe.before,
                axe.after
            ))),
        }
    }
}

fn follow() -> On {
    let lines = Mutex::new(Lines::default());
    Arc::new(move |e| lines.lock().unwrap_or_else(PoisonError::into_inner).hear(e))
}

// ----------------------------------------------------------------- what is asked for

/// Which numbers an option takes
struct Range {
    least: f64,
    most: f64,
    whole: bool,
}
const COUNT: Range = Range { least: 1.0, most: f64::INFINITY, whole: true };

fn number(v: &Given, name: &str, Range { least, most, whole }: Range) -> Done<Option<f64>> {
    let Some(text) = v.text(name) else { return Ok(None) };
    let n = if js::trim(text).is_empty() { f64::NAN } else { js::to_number(text) };
    if (least..=most).contains(&n) && !(whole && n.fract() != 0.0) && !(whole && n.is_infinite()) {
        return Ok(Some(n));
    }
    let kind = if whole { "whole " } else { "" };
    let range = match () {
        () if most.is_finite() => format!(" from {least} to {most}"),
        () if least > 0.0 => format!(" from {least} on"),
        () => String::new(),
    };
    usage(format!("--{name} needs a {kind}number{range}, not \"{text}\""))
}

fn count(v: &Given, name: &str) -> Done<Option<usize>> {
    Ok(number(v, name, COUNT)?.map(|n| n as usize))
}

/// One call: what was typed in, who hears what happens, and the way to stop it
struct Call {
    v: Given,
    on: Option<On>,
    signal: CancellationToken,
}

impl Call {
    fn has(&self, name: &str) -> bool {
        self.v.has(name)
    }
    /// Tells it, unless only the result is wanted
    fn tell(&self, t: &str) {
        if !self.has("quiet") {
            say(t);
        }
    }
    fn note(&self, t: String) {
        if let Some(on) = &self.on {
            on(Event::Note(t));
        }
    }
    /// The path of unsnag.json
    fn file(&self) -> PathBuf {
        resolve(self.v.text("config").filter(|t| !t.is_empty()).unwrap_or("unsnag.json"))
    }
    /// The file with the fixes, if one was given
    fn patch(&self) -> Option<PathBuf> {
        self.v.text("patch").filter(|t| !t.is_empty()).map(resolve)
    }
    fn browser(&self) -> Done<Option<Engine>> {
        Ok(self.v.text("browser").filter(|t| !t.is_empty()).map(str::parse).transpose()?)
    }

    /// What the options change in unsnag.json. Only what was really given.
    fn over(&self) -> Done<Map<String, Value>> {
        let v = &self.v;
        let text = |name: &str| v.text(name).map(Value::from);
        let whole = |n: Option<f64>| n.map(|n| json!(n as u64));
        let all = [
            ("model", text("model")),
            ("fixer", text("fixer")),
            ("judge", text("judge")),
            ("also", v.has("also").then(|| json!(v.words("also")))),
            ("browser", text("browser")),
            ("tries", whole(number(v, "tries", COUNT)?)),
            ("rounds", whole(number(v, "rounds", Range { least: 0.0, ..COUNT })?)),
            ("parallel", whole(number(v, "parallel", COUNT)?)),
            ("maxCost", number(v, "max-cost", Range { least: 0.0, whole: false, ..COUNT })?.map(Value::from)),
            ("patch", self.patch().map(|p| json!(p))),
        ];
        Ok(all.into_iter().filter_map(|(k, x)| Some((k.to_string(), x?))).collect())
    }

    /// unsnag.json as it is, for what only looks
    async fn config(&self) -> Done<Config> {
        Ok(load_config(&near(self.file()), Read { over: self.over()?, live: true, from: None }).await?)
    }

    /// unsnag.json with the options of this call. A site that was given counts more than the one in the file.
    async fn settings(&self, text: &str) -> Done<Config> {
        let mut from = None;
        if !text.is_empty() {
            let mut at = named(text).await?;
            let whole = |p: &str| resolve(if p.is_empty() { "." } else { p }).to_string_lossy().into_owned();
            if !at.folder.is_empty() {
                at.folder = whole(&at.folder);
            }
            if !at.serve.is_empty() {
                at.cwd = whole(&at.cwd);
            }
            from = Some(at);
        }
        let mut config = load_config(&near(self.file()), Read { over: self.over()?, live: self.has("live"), from }).await?;
        let want = self.v.words("task");
        if !want.is_empty() {
            config.tasks = chosen(&config.tasks, &want)?;
        }
        Ok(config)
    }

    fn options(&self, fixes: Vec<Fix>) -> Options {
        Options { on: self.on.clone(), signal: Some(self.signal.clone()), fixes, ..Options::default() }
    }
}

/// The tasks with these words in their name. Whoever writes a whole name means only this one.
fn chosen(tasks: &[Task], want: &[String]) -> Done<Vec<Task>> {
    let hits = |w: &String| {
        let l = w.to_lowercase();
        let exact: Vec<usize> = (0..tasks.len()).filter(|i| tasks[*i].name.to_lowercase() == l).collect();
        if exact.is_empty() { (0..tasks.len()).filter(|i| tasks[*i].name.to_lowercase().contains(&l)).collect() } else { exact }
    };
    let all: Vec<Vec<usize>> = want.iter().map(hits).collect();
    if let Some(none) = all.iter().position(Vec::is_empty) {
        let names: Vec<_> = tasks.iter().map(|t| t.name.as_str()).collect();
        return usage(format!("No task is called \"{}\". There are: {}", want[none], names.join(", ")));
    }
    Ok(tasks.iter().enumerate().filter(|(i, _)| all.iter().any(|l| l.contains(i))).map(|(_, t)| t.clone()).collect())
}

fn data(path: &Path) -> Done<Value> {
    let read = || serde_json::from_str(fs::read_to_string(path)?.trim_start_matches('\u{feff}')).map_err(Error::from);
    read().map_err(|e| Stop::Broken(Error::new(format!("{} cannot be read: {e}", near(path)))))
}

/// The site somebody has typed in. A single word that is nothing we know is a typing mistake, and no command to run.
async fn named(text: &str) -> Done<Source> {
    let s = source(text, Path::new(".")).await?;
    let word = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if s.serve == js::trim(text) && word(&s.serve) {
        return usage(format!("There is no command \"{text}\", and no folder with this name."));
    }
    Ok(s)
}

/// Can all the AIs be asked? Better to find out before anything is started.
fn brains(config: &Config) -> Done<()> {
    let m = config.minds();
    let Some(no) = [m.model, m.fixer, m.judge].into_iter().chain(config.also.clone()).find(|m| !usable(m)) else { return Ok(()) };
    match no.split_once(':').filter(|(kind, _)| !kind.is_empty() && kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) {
        Some(("custom", _)) => broken(format!("{no} needs PACENOTE_BASE_URL, the address of your server.")),
        Some((kind, _)) => broken(format!("{no} needs a key in {}_API_KEY.", kind.to_uppercase())),
        None => broken(
            "This needs an AI. Sign in with `ant auth login`, or set ANTHROPIC_API_KEY, or install Claude Code, or take another one, such as --model ollama:<name>.\nWithout an AI there is: unsnag scan",
        ),
    }
}

fn patch_at(path: &Path) -> Done<Patch> {
    checked(&data(path)?).map_err(|e| Stop::Broken(Error::new(format!("{}: {e}", near(path)))))
}

/// The fixes there are, or none.
fn fixes_at(path: &Path) -> Done<Patch> {
    if path.exists() { patch_at(path) } else { Ok(Patch::from(vec![])) }
}

fn needed(path: &Path) -> Done<Patch> {
    if path.exists() { patch_at(path) } else { usage(format!("There is no {} yet. `unsnag` makes it.", near(path))) }
}

/// On GitHub, the result stands on the page of the run.
fn on_github(text: &str) -> Done<()> {
    let Some(file) = std::env::var_os("GITHUB_STEP_SUMMARY").filter(|f| !f.is_empty()) else { return Ok(()) };
    let mut file = fs::OpenOptions::new().append(true).create(true).open(file)?;
    Ok(write!(file, "{text}\n\n")?)
}

/// The same change is not worth a new pull request.
fn alike(a: &[Fix], b: &[Fix]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b))
}

/// How a site is typed in again: what `guess` has found
fn example(g: Option<&Source>) -> String {
    match g {
        Some(g) if !g.folder.is_empty() => g.folder.clone(),
        Some(g) => format!("\"{}\"", g.serve),
        None => "localhost:3000".into(),
    }
}

fn no_tasks<T>(c: &Call) -> Done<T> {
    usage(format!("There are no tasks in {} yet. `unsnag init` writes them.", near(c.file())))
}

// ----------------------------------------------------------------------- commands

async fn first(text: &str, c: &Call) -> Done<u8> {
    let config = if !text.is_empty() {
        let Source { site, folder, serve, cwd } = named(text).await?;
        Config {
            site,
            folder,
            serve,
            cwd: if cwd.is_empty() { ".".into() } else { cwd.into() },
            browser: c.browser()?,
            ..Config::default()
        }
    } else if c.file().exists() {
        c.config().await?
    } else {
        return usage(format!("Which site? For example: unsnag scan {}", example(guess(Path::new(".")).await.as_ref())));
    };
    // The fixes belong to the site in unsnag.json. For another one they have to be asked for.
    let fixes = match c.patch() {
        _ if c.has("bare") => vec![],
        Some(path) => needed(&path)?.fixes,
        None if config.patch.as_os_str().is_empty() => vec![],
        None => fixes_at(&config.patch)?.fixes,
    };
    let max = number(&c.v, "max", Range { least: 0.0, ..COUNT })?;
    let pages = count(&c.v, "pages")?.unwrap_or(12);
    // The same words for everything that cannot be an address, and no browser is started for it.
    if !config.site.is_empty() {
        url::Url::parse(&config.site).map_err(|_| Error::new("Invalid URL"))?;
    }
    let t0 = Instant::now();
    let told = c.on.clone();
    let tell: Option<Say> = told.map(|on| Arc::new(move |t: &str| on(Event::Note(t.into()))) as Say);
    let r = scan(&config, Quick { fixes: &fixes, pages, signal: Some(c.signal.clone()), say: tell, ..Quick::default() }).await?;
    if c.has("json") {
        print(&json::pretty(&r, 2));
    } else {
        print(&unclear(&r));
    }
    let head = format!("### Unsnag: {} of {}", r.clear, few(r.controls, "thing says what it is", "things say what they are"));
    on_github(&format!("{head}\n\n{}", block(&unclear(&r))))?;
    let with = if fixes.is_empty() { String::new() } else { format!(" with {}", few(fixes.len(), "fix", "fixes")) };
    let again = match text {
        "" if config.tasks.is_empty() => " init".to_string(),
        "" => String::new(),
        _ if text.contains(js::is_space) => format!(" init \"{text}\""),
        _ => format!(" init {text}"),
    };
    c.tell(&dim(&format!(
        "\n{}{with}, {} seconds. Whether this really stops anybody is what `unsnag{again}` finds out.",
        few(r.pages.len(), "page", ""),
        js::fixed(since(t0) as f64 / 1000.0, 1)
    )));
    Ok(u8::from(max.is_some_and(|max| (r.controls - r.clear) as f64 > max)))
}

/// The result of a scan, the worst first.
fn unclear(r: &Scan) -> String {
    if r.controls == 0 {
        return "There is nothing to click or to fill in. If there should be, try it with --browser chrome.".into();
    }
    if r.controls == r.clear {
        return match r.controls {
            1 => "The only thing one can click or fill in says what it is.".into(),
            n => format!("All {n} things one can click or fill in say what they are."),
        };
    }
    let wide = columns().max(80);
    let share = r.clear * 100 / r.controls;
    let mut out = vec![if r.controls == 1 {
        "The only thing one can click or fill in does not say what it is:".into()
    } else {
        format!("{} of {} things one can click or fill in say what they are ({share} %). The others:", r.clear, r.controls)
    }];
    for (what, title) in UNCLEAR {
        let list: Vec<&Finding> = r.findings.iter().filter(|f| f.what == what).collect();
        if list.is_empty() {
            continue;
        }
        out.extend([String::new(), ink(1, &capital(title))]);
        for f in list.iter().take(8) {
            let name = if what == "sign" || (what != "role" && !f.name.is_empty()) { format!("  “{}”", f.name) } else { String::new() };
            let more = if f.pages.len() > 1 { format!(" and {} more", f.pages.len() - 1) } else { String::new() };
            let page = f.pages.first().map(String::as_str).unwrap_or_default();
            let left = format!(
                "{:>5} × {}  {}",
                f.count,
                pad(&cut(&format!("{}{name}", f.find), 44), 44),
                pad(&cut(&format!("{page}{more}"), 24), 24)
            );
            let html = js::spaced(&f.html);
            // Without room next to it, nearly all of it is shown, over several lines.
            let shown = match wide as isize - js::len(&left) as isize - 3 {
                room if room > 0 => cut(&html, room as usize),
                room => format!("{}…", js::slice(&html, 0, js::len(&html).saturating_sub(1 + room.unsigned_abs()))),
            };
            out.push(format!("{left}  {}", ink(2, &shown)));
        }
        if list.len() > 8 {
            out.push(ink(2, &format!("        and {} more kinds, --json shows all", list.len() - 8)));
        }
    }
    out.join("\n")
}

/// Finds out how the site is started, lets an AI write the tasks, and keeps them in unsnag.json. Returns how many there are.
async fn begin(text: &str, c: &Call) -> Done<usize> {
    let path = c.file();
    let dir = path.parent().unwrap_or(Path::new("/")).to_path_buf();
    let mut rest = match path.exists().then(|| data(&path)).transpose()? {
        Some(Value::Object(all)) => all,
        _ => Map::new(),
    };
    let known = match rest.shift_remove("tasks") {
        Some(Value::Array(list)) => list,
        _ => vec![],
    };
    let mut at = if text.is_empty() { None } else { Some(named(text).await?) };
    if at.is_none() && !["site", "serve", "folder"].iter().any(|k| json::truthy(rest.get(*k))) {
        at = Some(asked().await?);
    }
    if let Some(at) = &mut at {
        // Paths in the file are seen from where the file is.
        let seen = |p: &str| match relative(&dir, &resolve(if p.is_empty() { "." } else { p })).to_string_lossy().into_owned() {
            p if p.is_empty() => ".".to_string(),
            p => p,
        };
        for k in ["site", "serve", "folder", "keep", "cwd"] {
            rest.shift_remove(k);
        }
        if !at.folder.is_empty() {
            at.folder = seen(&at.folder);
        }
        if !at.serve.is_empty() && seen(&at.cwd) != "." {
            at.cwd = seen(&at.cwd);
        }
    }
    let mut chosen = c.over()?;
    if let Some(p) = c.patch() {
        chosen.insert("patch".into(), json!(relative(&dir, &p)));
    }
    let mut set = Map::from_iter([("$schema".to_string(), Value::from(SCHEMA))]);
    if let Some(Value::Object(at)) = at.map(|at| json!(at)) {
        set.extend(at);
    }
    set.extend(rest);
    set.extend(chosen);
    let whole = |set: &Map<String, Value>| {
        let mut all = set.clone();
        all.insert("tasks".into(), known.clone().into());
        complete(&all.into(), &dir, c.has("live"), "")
    };
    let mut config = whole(&set)?;
    brains(&config)?;

    if !config.serve.is_empty() && config.site.is_empty() && !config.keep {
        c.tell(&dim(&format!("Starting the site: {}", config.serve)));
        let r = try_out(&config).await?;
        if !r.two {
            set.insert("keep".into(), true.into());
            config = whole(&set)?;
            let why = cut(r.why.split('\n').next_back().unwrap_or_default(), 120);
            c.note(format!("Only one copy of it can run at a time ({why}). So the visitors share it and come one after the other."));
        } else if r.ms > 4000 {
            let seconds = js::number(js::round(r.ms as f64 / 1000.0));
            c.note(format!(
                "One copy takes {seconds} seconds to start, and every visitor gets a new one. A finished build would be faster, if you have one."
            ));
        }
    } else if !config.site.is_empty() && config.reset.is_empty() {
        c.note("All visitors share this one site. If it remembers what they do, say in unsnag.json how to put it back (\"reset\"), or how to start copies of it (\"serve\").".into());
    }

    let t0 = Instant::now();
    let o = init::Options {
        on: c.on.clone(),
        signal: Some(c.signal.clone()),
        count: count(&c.v, "count")?.unwrap_or(12),
        pages: count(&c.v, "pages")?.unwrap_or(8),
        ..init::Options::default()
    };
    let r = draft(&config, o).await?;
    if r.tasks.is_empty() && known.is_empty() {
        let why: Vec<_> = r.dropped.iter().map(|d| format!("  {}: {}", d.task.name, d.why)).collect();
        return broken(format!(
            "No task could be proven, so there is nothing to test with.\n{}\nYou can write tasks into {} by hand.",
            why.join("\n"),
            near(&path)
        ));
    }
    fs::create_dir_all(&dir)?;
    let all: Vec<Value> = known.iter().cloned().chain(r.tasks.iter().map(|t| t.raw().clone())).collect();
    fs::write(&path, written(&set, &all))?;
    if c.has("json") {
        print(&json::pretty(&json!({ "config": path, "tasks": r.tasks, "dropped": r.dropped, "spent": r.spent, "ms": since(t0) }), 2));
    } else {
        print(&begun(&r, &path, !known.is_empty()));
    }
    c.tell(&dim(&format!("\n{}", cost(&r.spent, since(t0)))));
    Ok(all.len())
}

/// Asks the person where the site is.
async fn asked() -> Done<Source> {
    let g = guess(Path::new(".")).await;
    if !person() {
        return usage(format!("Which site? For example: unsnag init {}", example(g.as_ref())));
    }
    let idea = g.as_ref().map(|g| format!("\nEnter takes: {}", if g.serve.is_empty() { &g.folder } else { &g.serve })).unwrap_or_default();
    let said = question(&format!("Where is your site? An address, a folder, or the command that starts it.{idea}\n> ")).await;
    match g {
        _ if !said.is_empty() => named(&said).await,
        Some(g) => Ok(g),
        None => usage("Which site? For example: unsnag init localhost:3000"),
    }
}

/// The new tasks, for people
fn begun(r: &init::Draft, path: &Path, more: bool) -> String {
    let wide = r.tasks.iter().map(|t| js::len(&t.name)).max().unwrap_or(0).min(24);
    let row = |t: &Task| format!("  {} {} {}", pad(&cut(&t.name, wide), wide), if t.hold { "*" } else { " " }, t.goal);
    let rows: Vec<_> = r.tasks.iter().map(row).collect();
    let mut out = format!(
        "\n{} in {}. An AI has done each of them once, and the check at the end was right:\n{}",
        few(r.tasks.len(), if more { "new task" } else { "task" }, ""),
        near(path),
        rows.join("\n")
    );
    if r.tasks.iter().any(|t| t.hold) {
        out += "\n\n* kept back: the AI that writes the fixes never sees it";
    }
    if !r.dropped.is_empty() {
        let rows: Vec<_> = r.dropped.iter().map(|d| format!("  {}: {}", d.task.name, cut(&js::spaced(&d.why), 140))).collect();
        out += &format!("\n\nLeft out, because nobody could do them or the check was wrong:\n{}", rows.join("\n"));
    }
    out
}

/// What came out, in a few lines. `old`: there were fixes before
fn outcome(r: &Outcome, config: &Config, files: &Files, old: bool) -> String {
    let (before, after) = (&r.all.before, &r.all.after);
    if r.fixes.is_empty() {
        let none = if before.ok == before.tries {
            format!("All {} tries worked. There is nothing to fix.", before.tries)
        } else {
            let report = near(&files.report);
            format!("{} of {} tries worked, and no fix made it better. {report} shows where they got stuck.", before.ok, before.tries)
        };
        let idle = if old {
            format!("\nWithout {} the site does just as well, so you can delete it, and unsnag.js.", near(&config.patch))
        } else {
            String::new()
        };
        return none + &idle;
    }
    let better = after.ok >= before.ok && before.steps > after.steps;
    let fewer = if better { format!(", with {} % fewer steps", percent(before.steps, after.steps)) } else { String::new() };
    let mut out = vec![format!(
        "{}{fewer}.",
        ink(1, &format!("{} of {} tries worked before, {} of {} with the fixes", before.ok, before.tries, after.ok, after.tries))
    )];
    let sides = |name: &str, c: &crate::stats::Compared| {
        let (b, a) = (&c.before, &c.after);
        format!("{name}: {} of {} before, {} of {} with the fixes.", b.ok, b.tries, a.ok, a.tries)
    };
    out.extend(r.hold.iter().map(|c| sides("Tasks the fixer never saw", c)));
    out.extend(r.also.iter().map(|m| sides(&m.model, &m.all)));
    if after.ok > before.ok {
        out.push(odds(r.all.chance));
    }
    let script = files.script.file_name().unwrap_or_default().to_string_lossy();
    let list = [
        (&files.patch, format!("{}, to read and to keep", few(r.fixes.len(), "fix", "fixes"))),
        (&files.script, format!("the same for your website: <script src=\"/{script}\"></script>, first in the head of every page")),
        (&files.report, "what happened, step by step".into()),
        (&files.list, "the fixes as a list for your source code, or for your coding agent".into()),
    ];
    let wide = list.iter().map(|(f, _)| js::len(&near(f))).max().unwrap_or(0);
    out.push(String::new());
    out.extend(list.iter().map(|(f, what)| format!("  {}  {}", pad(&near(f), wide), ink(2, what))));
    out.extend([String::new(), "See it: unsnag serve. Look after it: unsnag check".into()]);
    out.join("\n")
}

async fn everything(text: &str, c: &Call) -> Done<u8> {
    let mut text = text;
    if !c.file().exists() {
        if text.is_empty() {
            if let Some(name) = c.v.text("config").filter(|t| !t.is_empty()) {
                return usage(format!("There is no {name}."));
            }
            say(
                "There is no unsnag.json here yet.\n\n  unsnag scan <site>   a first look, free and without an AI\n  unsnag init <site>   an AI writes down what people do on your site\n  unsnag demo          shows all of it on a small shop\n\nSee: unsnag --help",
            );
            return Ok(2);
        }
        begin(text, c).await?;
        if !agrees("\nNow AI agents try these tasks, before and after the fixes. With Claude that costs about one dollar and takes around ten minutes. Go on?", &c.v).await {
            say("Read the tasks, change what is not right, and then run: unsnag");
            return Ok(0);
        }
        text = "";
    }
    let config = c.settings(text).await?;
    if config.tasks.is_empty() {
        return no_tasks(c);
    }
    brains(&config)?;
    let m = mend(config, c, &[]).await?;
    if c.has("json") {
        let mut out = briefly(&m.r);
        out["files"] = json!(m.files);
        print(&json::pretty(&out, 2));
    }
    Ok(0)
}

/// What `mend` has done
struct Mended {
    r: Outcome,
    files: Files,
    /// are the fixes other ones than before?
    changed: bool,
    /// share of the tasks that work now
    rate: f64,
}

/// Tries, fixes, tries again, and keeps what came out.
/// `lost`: tasks that worked before. If they still do not, that must not be forgotten.
async fn mend(mut config: Config, c: &Call, lost: &[&Tried]) -> Done<Mended> {
    let old = if c.has("fresh") { vec![] } else { fixes_at(&config.patch)?.fixes };
    // With only some of the tasks, the fixes for the whole site must not be replaced.
    if c.has("task") {
        config.patch = config.out.join(config.patch.file_name().unwrap_or_default());
    }
    let minds = config.minds();
    c.tell(&dim(&format!(
        "{}, {} each. {} visits, {} writes the fixes.",
        few(config.tasks.len(), "task", ""),
        few(config.tries, "try", "tries"),
        minds.model,
        minds.fixer
    )));
    let mut r = improve(&config, c.options(old.clone())).await?;
    let works: IndexMap<&str, bool> =
        r.all.tasks.iter().map(|t| (t.task.as_str(), t.after.iter().filter(|ok| **ok).count() * 2 >= t.after.len())).collect();
    let good = |name: &str| works.get(name).copied().unwrap_or(false);
    let rate = r.tasks.iter().filter(|t| good(&t.name)).count() as f64 / r.tasks.len() as f64;
    let still = lost.iter().filter(|t| !good(&t.task)).map(|t| (t.task.clone(), t.was.clone())).collect();
    r.lost = still;
    let files = save(&r, &config).await?;
    if !c.has("json") {
        print(&format!("\n{}", outcome(&r, &config, &files, !old.is_empty() && !c.has("task"))));
    }
    if c.has("task") && !r.fixes.is_empty() {
        c.tell(&dim("Only some tasks were tried, so the fixes for the whole site stay as they were."));
    }
    c.tell(&dim(&format!("\n{}", cost(&r.spent, r.ms))));
    on_github(&state(&r))?;
    let changed = !r.fixes.is_empty() && !alike(&r.fixes, &old);
    Ok(Mended { r, files, changed, rate })
}

/// How the tasks went, for people. `again`: new fixes are looked for right away
fn looked(r: &Check, lost: usize, proven: bool, again: bool) -> String {
    let wide = r.tasks.iter().map(|t| js::len(&t.task)).max().unwrap_or(0).min(30);
    let row = |t: &Tried| {
        let mark = if t.ok {
            ink(32, "✓")
        } else if t.lost {
            ink(31, "✕")
        } else {
            ink(33, "–")
        };
        let more = if t.ok {
            let at = if t.tries.len() > 1 { format!(", at try {}", t.tries.len()) } else { String::new() };
            ink(2, &format!("{}{at}", few(t.steps, "step", "")))
        } else {
            let was = if t.was.is_empty() { String::new() } else { ink(2, &format!("  ({} when the fixes were made)", t.was)) };
            format!("{}{was}", cut(&t.why, 100))
        };
        format!("{mark} {}  {more}", pad(&cut(&t.task, wide), wide))
    };
    let rows: Vec<_> = r.tasks.iter().map(row).collect();
    let good = r.tasks.iter().filter(|t| t.ok).count();
    let tail = if lost > 0 && proven {
        let next = if again { "" } else { ". `unsnag` looks for new fixes" };
        format!(". {lost} worked before and {} not any more{next}", if lost == 1 { "does" } else { "do" })
    } else {
        String::new()
    };
    format!("{}\n\n{good} of {} with {}{tail}.", rows.join("\n"), few(r.tasks.len(), "task works", "tasks work"), r.model)
}

async fn look(text: &str, c: &Call) -> Done<u8> {
    let config = c.settings(text).await?;
    if config.tasks.is_empty() {
        return no_tasks(c);
    }
    let min = number(&c.v, "min", Range { least: 0.0, most: 100.0, whole: false })?;
    brains(&config)?;
    let patch = fixes_at(&config.patch)?;
    let t0 = Instant::now();
    let r = check(&config, &patch, c.has("bare"), c.options(vec![])).await?;
    let lost: Vec<&Tried> = r.tasks.iter().filter(|t| t.lost).collect();
    let too_few = |rate: f64, lost: bool| min.map_or(lost, |min| rate * 100.0 < min);
    let mut bad = too_few(r.rate, !lost.is_empty());
    let again = c.has("fix") && !c.has("bare") && (bad || !r.stale.is_empty());
    let mut said =
        json!({ "ok": !bad, "rate": r.rate, "tasks": r.tasks, "stale": r.stale, "model": r.model, "spent": r.spent, "ms": since(t0) });
    if !c.has("json") {
        print(&looked(&r, lost.len(), patch.proof.is_some(), again));
        if !r.stale.is_empty() {
            let rows: Vec<_> = r.stale.iter().map(|s| format!("  {}  on {}", s.fix.find, s.page)).collect();
            print(&format!(
                "{} nothing any more, and something new has no name there, so the page has changed:\n{}",
                few(r.stale.len(), "fix finds", "fixes find"),
                rows.join("\n")
            ));
        }
    }
    c.tell(&dim(&format!("\n{}", cost(&r.spent, since(t0)))));
    on_github(&state_of_check(&r))?;
    if again {
        c.tell(&format!(
            "\n{}, so new fixes are looked for.",
            if bad { "Something does not work any more" } else { "The site has changed" }
        ));
        let m = mend(config, c, &lost).await?;
        let still: Vec<&str> = m.r.lost.keys().map(String::as_str).collect();
        bad = too_few(m.rate, !still.is_empty());
        if bad {
            c.tell(&match min {
                None => format!("Still not working: {}", still.join(", ")),
                Some(_) => format!("Only {} % of the tasks work.", (m.rate * 100.0).floor()),
            });
        }
        let mut fixed = Map::from_iter([("changed".to_string(), json!(m.changed)), ("still".to_string(), json!(still))]);
        if let Value::Object(all) = briefly(&m.r) {
            fixed.extend(all);
        }
        fixed.insert("files".into(), json!(m.files));
        said["ok"] = json!(!bad);
        said["fixed"] = fixed.into();
    }
    if c.has("json") {
        print(&json::pretty(&said, 2));
    }
    Ok(u8::from(bad))
}

/// Shows the site with the fixes until somebody presses Ctrl+C.
async fn show(text: &str, c: &Call) -> Done<u8> {
    let config = if text.is_empty() {
        c.config().await?
    } else {
        let Source { site, folder, serve, cwd } = named(text).await?;
        Config { site, folder, serve, cwd: resolve(if cwd.is_empty() { "." } else { &cwd }), ..Config::default() }
    };
    let own = Some(&config.patch).filter(|p| !p.as_os_str().is_empty()).cloned();
    let path = c.patch().or(own).unwrap_or_else(|| resolve("unsnag.patch.json"));
    let fixes = needed(&path)?.fixes;
    let port = number(&c.v, "port", Range { most: 65535.0, ..COUNT })?.map(|n| n as u16);
    let app = App::new(Config { keep: true, reset: String::new(), ..config });
    let copy = app.take().await?;
    let given = url::Url::parse(&copy.url)?;
    let origin = given.origin().ascii_serialization();
    let open = |at: u16| {
        let script = proxy::fresh(path.clone(), Arc::new(|t: &str| say(t)));
        let origin = &origin;
        async move { proxy::serve(origin, script, at, Arc::new(|t: &str| say(&dim(t)))).await }
    };
    let s = match open(port.unwrap_or(4400)).await {
        // If nobody has asked for a certain port, any other will do.
        Err(_) if port.is_none() => open(0).await?,
        s => s?,
    };
    print(&format!("{}{}", s.url, if given.path() == "/" { "" } else { given.path() }));
    c.tell(&dim(&format!(
        "This is {origin} with {} from {}. If you change that file, reload the page.\nunsnag.check() in the browser console shows what every fix does. Ctrl+C ends it.",
        few(fixes.len(), "fix", "fixes"),
        near(&path)
    )));
    c.signal.cancelled().await;
    s.close();
    copy.stop().await;
    app.close().await;
    Ok(0)
}

/// The file with the fixes: the one that was given, or the one of unsnag.json, or the usual one
async fn patch_file(c: &Call) -> Done<PathBuf> {
    Ok(match c.patch() {
        Some(path) => path,
        None if c.file().exists() => load_config(&near(c.file()), Read { live: true, ..Read::default() }).await?.patch,
        None => resolve("unsnag.patch.json"),
    })
}

async fn put(folder: Option<&String>, c: &Call) -> Done<u8> {
    let Some(folder) = folder.filter(|f| !f.is_empty()) else { return usage("Which folder? For example: unsnag apply dist") };
    if !Path::new(folder).is_dir() {
        return usage(format!("There is no folder {folder}."));
    }
    let fixes = needed(&patch_file(c).await?)?.fixes;
    let browser = Browser::launch(Launch { browser: c.browser()?, say: Some(Arc::new(|t: &str| say(t))), ..Launch::default() }).await?;
    let r = apply(&resolve(folder), &fixes, &browser, c.has("write")).await;
    browser.close().await;
    let r = r?;
    if c.has("json") {
        let files: Vec<_> = r.files.iter().map(|f| json!({ "file": f.file, "changes": f.changes })).collect();
        print(&json::pretty(&json!({ "written": c.has("write"), "files": files, "odd": r.odd, "left": r.left, "unused": r.unused }), 2));
        return Ok(0);
    }
    for f in &r.files {
        print(&ink(1, &f.file));
        let mut tags: IndexMap<usize, Vec<_>> = IndexMap::new();
        for change in &f.changes {
            tags.entry(change.at).or_default().push(change);
        }
        for list in tags.values().take(20) {
            let sets = list.iter().map(|x| {
                let was = x.was.as_ref().map(|was| ink(2, &format!(" instead of \"{}\"", cut(was, 40)))).unwrap_or_default();
                format!("{}=\"{}\"{was}", x.attr, cut(&x.now, 80))
            });
            print(&format!("{:>6}  {}  {}", list[0].line, ink(2, &cut(&list[0].tag, 60)), sets.collect::<Vec<_>>().join(" ")));
        }
        if tags.len() > 20 {
            print(&ink(2, &format!("        and {}", few(tags.len() - 20, "more tag", ""))));
        }
    }
    let n: usize = r.files.iter().map(|f| f.changes.len()).sum();
    let how = match n {
        0 => ".",
        _ if c.has("write") => ", all written.",
        _ => ". Nothing is written yet, --write does it.",
    };
    print(&format!("{}{} in {}{how}", if n > 0 { "\n" } else { "" }, few(n, "change", ""), few(r.files.len(), "file", "")));
    if !r.left.is_empty() {
        let (follow, stay) = if r.left.len() == 1 { ("it follows", "It stays") } else { ("they follow", "They stay") };
        print(&format!(
            "{} cannot stand in a file, because {follow} what happens on the page, such as \"switched on\". {stay} with unsnag.js.",
            few(r.left.len(), "fix", "fixes")
        ));
    }
    if !r.unused.is_empty() {
        let find: Vec<_> = r.unused.iter().map(|f| f.find.as_str()).collect();
        print(&format!(
            "{} nothing in these files, often because a script makes these parts: {}",
            few(r.unused.len(), "fix fits", "fixes fit"),
            cut(&find.join(", "), 200)
        ));
    }
    if !r.odd.is_empty() {
        print(&format!("Not read, because {} not UTF-8: {}", if r.odd.len() == 1 { "it is" } else { "they are" }, r.odd.join(", ")));
    }
    Ok(0)
}

async fn make(c: &Call) -> Done<u8> {
    let path = patch_file(c).await?;
    let patch = needed(&path)?;
    let script = path.with_file_name("unsnag.js");
    let code = build(&patch.fixes, &patch.made);
    fs::write(&script, &code)?;
    let size = js::fixed(js::len(&code) as f64 / 1024.0, 1);
    print(&format!("{} has {} and {size} KB. `unsnag check` tries them.", near(&script), few(patch.fixes.len(), "fix", "fixes")));
    Ok(0)
}

/// How a shell on this computer starts this program: by its name, if that finds it
fn own_name() -> String {
    let Ok(me) = std::env::current_exe() else { return "unsnag".into() };
    let whole = |p: PathBuf| p.canonicalize().ok();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let found = std::env::split_paths(&path).map(|d| d.join("unsnag")).find(|p| p.is_file());
    if found.and_then(whole) == whole(me.clone()) { "unsnag".into() } else { format!("\"{}\"", me.display()) }
}

/// The small shop, in a folder of its own.
async fn demo(c: Call) -> Done<u8> {
    let to = resolve("unsnag-demo");
    let file = to.join("unsnag.json");
    let shop = format!("{} demo-shop", own_name());
    if !file.exists() {
        fs::create_dir_all(&to)?;
        let text = include_str!("../demo/unsnag.json").replacen(
            "\"unsnag demo-shop --port {port}\"",
            &json!(format!("{shop} --port {{port}}")).to_string(),
            1,
        );
        fs::write(&file, text)?;
    }
    say(&format!(
        "{} has a small shop in it. It looks fine, but it was built without a thought for anybody who cannot see it.\nTo open it yourself: {shop}\n",
        near(&to)
    ));
    if !agrees("AI agents try 15 tasks there, three times each, before and after the fixes. With Claude that costs about $1 and takes 10 minutes. Start?", &c.v).await {
        say(&format!("Whenever you like: cd {} && unsnag", near(&to)));
        return Ok(0);
    }
    let mut c = c;
    c.v.set("config", file.to_string_lossy().into_owned());
    everything("", &c).await
}

/// The first time everything is put away. The second time it just ends, and the watchers put it away.
fn watch(signal: CancellationToken, quiet: bool) {
    let stop = move || {
        if ASKING.load(Ordering::SeqCst) {
            leave();
        }
        if signal.is_cancelled() {
            std::process::exit(130);
        }
        say(if quiet { "" } else { "\nStopping…" });
        signal.cancel();
    };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let (Ok(mut int), Ok(mut term)) = (signal(SignalKind::interrupt()), signal(SignalKind::terminate())) else { return };
        tokio::spawn(async move {
            loop {
                tokio::select! { _ = int.recv() => {}, _ = term.recv() => {} }
                stop();
            }
        });
    }
    #[cfg(not(unix))]
    tokio::spawn(async move {
        while tokio::signal::ctrl_c().await.is_ok() {
            stop();
        }
    });
}

/// Does what was typed in, and returns the exit code.
pub async fn main(args: Vec<String>) -> u8 {
    let mut v = match parse(args, OPTIONS) {
        Ok(v) => v,
        Err(e) => {
            say(&format!("{e}\nSee: unsnag --help"));
            return 2;
        }
    };
    if v.has("version") {
        print(env!("CARGO_PKG_VERSION"));
        return 0;
    }
    let word = match v.rest.first().and_then(|w| WORDS.iter().find(|word| *word == w)) {
        Some(word) => {
            v.rest.remove(0);
            *word
        }
        None => "run",
    };
    if v.has("help") || word == "help" {
        print(&help());
        return 0;
    }
    let signal = CancellationToken::new();
    // A server simply ends. The watcher of its browser puts that away.
    if !matches!(word, "mcp" | "action" | "demo-shop") {
        watch(signal.clone(), word == "serve");
    }
    let done = run(word, Call { on: if v.has("quiet") { None } else { Some(follow()) }, v, signal: signal.clone() }).await;
    match done {
        Ok(code) => code,
        Err(_) if signal.is_cancelled() => 130,
        Err(Stop::Usage(e)) => {
            say(&format!("{}\nSee: unsnag --help", color(31, &e)));
            2
        }
        Err(Stop::Broken(e)) => {
            say(&color(31, &e.text));
            2
        }
    }
}

async fn run(word: &str, c: Call) -> Done<u8> {
    let text = c.v.rest.join(" ");
    match word {
        "scan" => first(&text, &c).await,
        "init" => {
            begin(&text, &c).await?;
            c.tell("\nRead the tasks once and change what is not right. Then run: unsnag");
            Ok(0)
        }
        "check" => look(&text, &c).await,
        "serve" => show(&text, &c).await,
        "apply" => put(c.v.rest.first(), &c).await,
        "build" => make(&c).await,
        "demo" => demo(c).await,
        "setup" => {
            let ask: Ask = Arc::new(|text| Box::pin(async move { question(&text).await }));
            Ok(setup::setup(&c.v, print, say, person().then_some(ask)).await?)
        }
        "mcp" => {
            let text = |name: &str| c.v.text(name).unwrap_or_default().to_string();
            mcp::serve(mcp::Options { model: text("model"), judge: text("judge"), browser: c.browser()?, cwd: None }).await?;
            Ok(0)
        }
        "action" => Ok(action::action().await),
        "demo-shop" => {
            let port = c.v.text("port").map(String::from).or_else(|| std::env::var("PORT").ok()).unwrap_or_default();
            shop::serve(Some(js::to_number(&port)).filter(|n| (1.0..65536.0).contains(n)).unwrap_or(4000.0) as u16).await?;
            Ok(0)
        }
        _ => everything(&text, &c).await,
    }
}
