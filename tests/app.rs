//! Copies of the website: started, put back, and never left behind.

mod site;

use pacenote::Result;
use pacenote::engine::Open;
use serde_json::{Value, json};
use site::{browser, page, run, scripted, wait};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use unsnag::app::{App, enter, free_port, side_by_side};
use unsnag::config::{Task, complete};
use unsnag::judge::{Told, judge, untouched};
use unsnag::source::try_out;

/// Counts how often it was asked. /zero puts it back.
const COUNTER: &str = "let n = 0; require('http').createServer((q, s) => { if (q.url === '/zero') n = 0; else n++; s.end(n + ' ' + process.pid); }).listen(process.env.PORT, '127.0.0.1');";
/// Starts another program, as many websites do. Says the numbers of both.
const DEEP: &str = "const c = require('child_process').spawn(process.execPath, ['-e', 'setInterval(() => {}, 1000)'], { stdio: 'ignore' }); require('http').createServer((q, s) => s.end(process.pid + ' ' + c.pid)).listen(process.env.PORT, '127.0.0.1');";

/// A folder that is gone at the end of the test
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let at = std::env::temp_dir().join(format!("unsnag-app-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&at).unwrap();
        Dir(at)
    }

    /// Writes a program and returns the command that starts it.
    fn program(&self, name: &str, code: &str) -> String {
        let at = self.0.join(name);
        std::fs::write(&at, code).unwrap();
        format!("node \"{}\"", at.display())
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn app(config: Value) -> App {
    App::new(complete(&config, Path::new(""), false, "").unwrap())
}

async fn get(url: &str) -> String {
    let web = reqwest::Client::builder().no_proxy().build().unwrap();
    web.get(url).send().await.unwrap().text().await.unwrap()
}

/// One visit that only asks once
async fn once(app: &App) -> Result<String> {
    let copy = app.take().await?;
    let said = get(&copy.url).await;
    copy.stop().await;
    Ok(said)
}

/// The same with a site of its own, which is closed at the end
async fn alone(config: Value) -> Result<String> {
    let app = app(config);
    let said = once(&app).await;
    app.close().await;
    said
}

fn lives(pid: &str) -> bool {
    Command::new("/bin/kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success()
}

async fn all_gone(pids: &str) -> bool {
    let end = Instant::now() + Duration::from_secs(3);
    while pids.split_whitespace().any(lives) {
        if Instant::now() > end {
            return false;
        }
        wait(20).await;
    }
    true
}

#[test]
fn a_copy_never_gets_a_port_on_which_somebody_else_answers() {
    run(async {
        let one = free_port().await.unwrap();
        // If one of the two is taken already, that is just as good.
        let others: Vec<_> = [1, 2]
            .iter()
            .filter_map(|k| std::net::TcpListener::bind(("127.0.0.1", 20_000 + (one - 20_000 + k) % 12_000)).ok())
            .map(|other| (other.local_addr().unwrap().port(), other))
            .collect();
        let next = free_port().await.unwrap();
        assert!(others.iter().all(|(port, _)| *port != next), "the port is taken");
        assert!(next > one || next < one - 6000, "the ports go up");
    })
}

#[test]
fn one_copy_for_all_is_put_back_before_every_visit() {
    run(async {
        let dir = Dir::new("one");
        let serve = dir.program("counter.cjs", COUNTER);
        let one = app(json!({ "serve": serve, "keep": true, "reset": "/zero", "tasks": [] }));
        let a = once(&one).await.unwrap();
        let copy = one.take().await.unwrap();
        get(&copy.url).await;
        let b = get(&copy.url).await;
        copy.stop().await;
        one.close().await;
        let (a, b) = (a.split_once(' ').unwrap(), b.split_once(' ').unwrap());
        assert_eq!((a.0, b.0), ("1", "2"));
        // It is one and the same.
        assert_eq!(a.1, b.1);
        assert!(all_gone(a.1).await);
        let asleep = json!({ "serve": serve, "keep": true, "reset": "echo \"the database is asleep\" && exit 4", "tasks": [] });
        assert_eq!(alone(asleep).await.unwrap_err().to_string(), r#""reset" did not work: the database is asleep"#);
        let silent = json!({ "serve": serve, "keep": true, "reset": "exit 4", "tasks": [] });
        assert_eq!(alone(silent).await.unwrap_err().to_string(), r#""reset" did not work: exit code 4"#);
        let s = site::site().page("/", "x").start().await;
        let lost = alone(json!({ "site": s.url, "reset": "/nowhere", "tasks": [] })).await.unwrap_err().to_string();
        assert_eq!(lost, r#""reset" did not work: /nowhere answered 404"#);
    })
}

#[test]
fn it_is_known_before_the_start_whether_visitors_can_have_copies_of_their_own() {
    run(async {
        let dir = Dir::new("try");
        let made = |serve: &str| complete(&json!({ "serve": serve, "tasks": [] }), Path::new(""), false, "").unwrap();
        let counter = made(&dir.program("counter.cjs", COUNTER));
        // This one insists on a file that only one can have, like a database that is locked.
        let at = dir.0.join("locked").display().to_string();
        let lock = format!(
            "const fs = require('fs'); try {{ fs.mkdirSync('{at}'); }} catch {{ console.error('database is locked'); process.exit(1); }} process.on('SIGTERM', () => {{ fs.rmdirSync('{at}'); process.exit(); }}); {COUNTER}"
        );
        let (lock, broken) = (made(&dir.program("lock.cjs", &lock)), made("exit 1"));
        let (good, one, none) = tokio::join!(try_out(&counter), try_out(&lock), try_out(&broken));
        let (good, one) = (good.unwrap(), one.unwrap());
        assert_eq!((good.two, good.why.as_str()), (true, ""));
        assert!(good.ms > 0 && good.ms < 20000, "{}", good.ms);
        assert!(!one.two && one.why.contains("database is locked"), "{one:?}");
        assert!(none.unwrap_err().to_string().contains("stopped right after its start"));
    })
}

#[test]
fn every_visitor_gets_a_fresh_copy_of_the_site() {
    run(async {
        let code = r#"let n=0;require("http").createServer((q,s)=>s.end(String(++n))).listen(process.env.PORT,"127.0.0.1")"#;
        let serve = format!("node -e '{code}'");
        let many = app(json!({ "serve": serve, "tasks": [] }));
        let visit = async || {
            let copy = many.take().await?;
            let seen = (get(&copy.url).await, get(&copy.url).await, copy.url.clone());
            copy.stop().await;
            Ok(seen)
        };
        let seen = side_by_side((0..4).map(|_| visit()), 3).await.unwrap();
        many.close().await;
        // The first answer was used up by the question whether the copy is ready.
        assert!(seen.iter().all(|(a, b, _)| (a.as_str(), b.as_str()) == ("2", "3")), "{seen:?}");
        let places: std::collections::HashSet<_> = seen.iter().map(|s| &s.2).collect();
        assert_eq!(places.len(), 4);

        let one = app(json!({ "serve": serve, "keep": true, "reset": "node -e \"fetch(process.env.SITE)\"", "tasks": [] }));
        assert_eq!((once(&one).await.unwrap(), once(&one).await.unwrap()), ("3".into(), "5".into()));
        one.close().await;

        let broken = alone(json!({ "serve": "echo \"no database\" && exit 3", "tasks": [] })).await.unwrap_err().to_string();
        assert_eq!(broken, "The site stopped right after its start.\nno database");
        let nowhere = alone(json!({ "serve": "node x.js", "cwd": "/not/there", "tasks": [] })).await.unwrap_err().to_string();
        assert_eq!(nowhere, "The site stopped right after its start.\nThere is no folder /not/there.");
    })
}

/// Holds a copy until it is killed. The next test starts it as a program of its own.
#[test]
#[ignore = "only for the next test"]
fn holds_a_copy() {
    let Ok(serve) = std::env::var("UNSNAG_TEST_SERVE") else { return };
    run(async {
        let one = app(json!({ "serve": serve, "keep": true, "tasks": [] }));
        let copy = one.take().await.unwrap();
        std::fs::write(std::env::var("UNSNAG_TEST_FILE").unwrap(), get(&copy.url).await).unwrap();
        wait(60000).await;
    })
}

#[test]
fn nothing_stays_behind_not_even_when_unsnag_is_killed_the_hard_way() {
    run(async {
        let dir = Dir::new("deep");
        let serve = dir.program("deep.cjs", DEEP);
        let pids = alone(json!({ "serve": serve, "tasks": [] })).await.unwrap();
        assert!(pids.contains(' ') && all_gone(&pids).await, "after a normal end");

        // Dropped without a word
        let dropped = app(json!({ "serve": serve, "tasks": [] }));
        let copy = dropped.take().await.unwrap();
        let pids = get(&copy.url).await;
        drop((copy, dropped));
        assert!(all_gone(&pids).await, "after a drop");

        let file = dir.0.join("pids");
        let mut other = Command::new(std::env::current_exe().unwrap());
        other.args(["--ignored", "--exact", "holds_a_copy"]).env("UNSNAG_TEST_SERVE", &serve).env("UNSNAG_TEST_FILE", &file);
        let mut other = other.stdout(Stdio::null()).spawn().unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        let mut left = String::new();
        while left.is_empty() && Instant::now() < end {
            wait(20).await;
            left = std::fs::read_to_string(&file).unwrap_or_default();
        }
        assert!(left.contains(' ') && left.split(' ').all(lives), "{left}");
        // On Unix this is SIGKILL.
        other.kill().unwrap();
        other.wait().unwrap();
        assert!(all_gone(&left).await, "after kill -9");
    })
}

#[test]
fn jobs_run_side_by_side_but_not_too_many_and_in_order() {
    run(async {
        let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let (now, most) = (&now, &most);
        let jobs = [30, 5, 20, 1, 10].into_iter().enumerate().map(|(i, ms)| async move {
            most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            wait(ms).await;
            now.fetch_sub(1, Ordering::SeqCst);
            Ok(i)
        });
        assert_eq!(side_by_side(jobs, 2).await.unwrap(), [0, 1, 2, 3, 4]);
        assert_eq!(most.load(Ordering::SeqCst), 2);
        let none: [std::future::Ready<Result<u8>>; 0] = [];
        assert!(side_by_side(none, 4).await.unwrap().is_empty());
    })
}

#[test]
fn the_door_is_opened_before_a_visit_and_a_check_knows_an_untouched_site() {
    run(async {
        let hello = |q: &site::Asked| {
            page(if q.header("cookie").is_empty() { "<h1>Sign in</h1>" } else { "<h1>Hello Ada</h1><p>3 open orders</p>" }).into()
        };
        let login = |_: &site::Asked| site::Said::from("ok").header("set-cookie", "who=ada; Path=/");
        let s = site::site().on("/", hello).on("POST /login", login).start().await;
        let b = browser().await;
        let app = app(json!({ "site": s.url, "enter": "await fetch('/login', { method: 'POST' })", "tasks": [] }));
        let ask = async |done: Value, start: &str| {
            let mut task = json!({ "name": "t", "goal": "g", "done": done });
            if !start.is_empty() {
                task["start"] = json!(start);
            }
            let r = untouched(&b, &app, &Task::from(task), None).await.unwrap();
            (r.passed, r.broken)
        };
        assert_eq!(ask(json!({ "text": "Hello Ada" }), "").await, (true, String::new()));
        assert_eq!(ask(json!({ "text": "No open orders" }), "").await, (false, String::new()));
        assert_eq!(ask(json!({ "text": "x" }), "/gone").await, (false, "/gone cannot be opened (404)".into()));
        let p = b.new_page(Open::default()).await.unwrap();
        let wrong = enter(&p, &s.url, "nothing.there()").await.unwrap_err().to_string();
        assert!(wrong.contains(r#""enter" did not work"#), "{wrong}");
        // A sentence is for the AI. What it says stays, and what it costs is counted.
        enter(&p, &s.url, &app.config.enter).await.unwrap();
        p.goto(&s.url).await.unwrap();
        let ai = scripted(|q| {
            let has = |text: &str| q.text.contains(text);
            json!({ "ok": has("HAS TO BE TRUE: Ada has orders") && has("3 open orders") && has("1. clicked it"), "why": "three are open" })
        });
        let task = |done: Value| Task::from(json!({ "name": "t", "goal": "g", "done": done }));
        let told = ["clicked it".to_string()];
        let see = task(json!({ "text": "Hello", "see": "Ada has orders" }));
        let r = judge(&p, &see, Told { told: &told, site: &s.url, ai: Some(&*ai), ..Default::default() }).await.unwrap();
        assert_eq!((r.ok, r.why.as_str(), r.spent.map(|s| s.calls), ai.seen().len()), (true, "three are open", Some(1), 1));
        // If the exact part is wrong already, nobody has to be asked.
        let see = task(json!({ "text": "Goodbye", "see": "x" }));
        assert!(!judge(&p, &see, Told { site: &s.url, ai: Some(&*ai), ..Default::default() }).await.unwrap().ok);
        assert_eq!(ai.seen().len(), 1);
        p.close().await;
        app.close().await;
    })
}
