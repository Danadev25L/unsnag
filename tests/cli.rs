//! The command as somebody types it, with a stand-in for the AI company.

mod fake;
mod folder;
mod shop;
mod site;

use fake::{Fake, Say};
use folder::Folder;
use futures_util::future::join_all;
use http_body_util::BodyExt;
use pacenote::js;
use serde_json::{Value, json};
use shop::{add, gift, goes, heart, more, save, tape, wrap, wrote};
use site::{Look, page, page_with};
use std::collections::VecDeque;
use std::fs;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::{Child, Command};
use unsnag::web::{Server, answer};

#[track_caller]
fn has(text: &str, pattern: &str) {
    assert!(js::re(pattern, "").is_match(text), "{pattern} is not in this:\n{text}");
}

fn browser() -> String {
    std::env::var("TEST_BROWSER").unwrap_or_else(|_| "lightpanda".into())
}

/// How the program ended, and what it wrote
struct Ran {
    code: i32,
    out: String,
    err: String,
}

/// A folder of its own, and an AI that knows the shop
struct Room {
    dir: Folder,
    ai: Fake,
    /// What the planner answers, one after the other
    plans: Arc<Mutex<VecDeque<Value>>>,
}

impl Room {
    async fn new(name: &str) -> Room {
        let plans: Arc<Mutex<VecDeque<Value>>> = Arc::default();
        let list = plans.clone();
        let ai = Fake::start(move |q: &fake::Asked| -> Say {
            match q.system.as_str() {
                s if s.starts_with("You operate") && q.text.contains("never ends") => Say::Never,
                s if s.starts_with("You operate") => goes(&q.text).into(),
                s if s.starts_with("You help AI agents") => {
                    let fixes: Value = [heart(), wrap(), more(), add()].iter().map(wrote).collect();
                    json!({ "drop": [], "fixes": fixes }).into()
                }
                s if s.starts_with("Names and states") => json!({ "wrong": [] }).into(),
                s if s.starts_with("You plan") => json!({ "tasks": list.lock().unwrap().pop_front().unwrap_or(json!([])) }).into(),
                s => panic!("nobody expected this: {s}"),
            }
        });
        Room { dir: Folder::new(&format!("cli-{name}")), ai: ai.await, plans }
    }

    /// An unsnag.json for the shop, with these settings instead of the usual ones
    fn shop(&self, other: Value) {
        let mut all = json!({ "serve": shop::SERVE, "browser": browser(), "tries": 2, "rounds": 1, "tasks": [save(), gift(), tape()] });
        all.as_object_mut().unwrap().extend(other.as_object().unwrap().clone());
        self.dir.write("unsnag.json", &all.to_string());
    }

    fn start(&self, args: &[&str], env: &[(&str, &str)]) -> Child {
        Command::new(env!("CARGO_BIN_EXE_unsnag"))
            .args(args)
            .current_dir(&self.dir.0)
            .env("PACENOTE_HOME", self.dir.at("home"))
            .env("PACENOTE_BASE_URL", format!("{}/v1", self.ai.url))
            .env("PACENOTE_FAST_MODEL", "custom:quick")
            .env("PACENOTE_MODEL", "custom:strong")
            .env("NO_COLOR", "1")
            .env("GITHUB_STEP_SUMMARY", "")
            .env("CI", "")
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap()
    }

    async fn run(&self, args: &[&str], env: &[(&str, &str)]) -> Ran {
        ended(self.start(args, env)).await
    }

    fn read(&self, name: &str) -> String {
        fs::read_to_string(self.dir.0.join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn json(&self, name: &str) -> Value {
        serde_json::from_str(&self.read(name)).unwrap()
    }
}

async fn ended(child: Child) -> Ran {
    let r = child.wait_with_output().await.unwrap();
    let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
    Ran { code: r.status.code().unwrap_or(-1), out: text(r.stdout), err: text(r.stderr) }
}

fn some(json: &str) -> Value {
    serde_json::from_str(json).unwrap_or_else(|e| panic!("{e}:\n{json}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn help_version_and_clear_words_for_whatever_is_wrong() {
    let room = Room::new("wrong").await;
    let at = "http://localhost:1";
    fs::create_dir_all(room.dir.at("empty")).unwrap();
    room.dir.write("odd.json", &json!({ "site": at, "task": [] }).to_string());
    room.dir.write("none.json", &json!({ "site": at, "tasks": [] }).to_string());
    room.dir.write("public.json", &json!({ "site": "https://example.com", "tasks": [gift()] }).to_string());
    room.dir.write("some.json", &json!({ "site": at, "tasks": [gift()] }).to_string());
    room.dir.write("patch.json", r#"{ "unsnag": 1, "fixes": [{ "page": "*", "find": "a", "set": { "onclick": "x()" } }] }"#);
    let cases = [
        ("--help", 0, "unsnag scan <site>"),
        ("help", 0, "Exit codes: 0 done"),
        ("--version", 0, r"^\d+\.\d+\.\d+\n$"),
        ("", 2, r"There is no unsnag\.json here yet\.\n\n {2}unsnag scan <site>"),
        ("--wrong", 2, r"Unknown option '--wrong'\nSee: unsnag --help"),
        ("scan", 2, r"Which site\? For example: unsnag scan localhost:3000"),
        ("scan http://", 2, "^Invalid URL\n$"),
        ("scan localhost:99999", 2, "^Invalid URL\n$"),
        ("scn -c some.json", 2, r#"There is no command "scn", and no folder with this name"#),
        ("-c some.json --tries many", 2, r#"--tries needs a whole number from 1 on, not "many""#),
        ("check -c some.json --min 120", 2, "--min needs a number from 0 to 100"),
        ("-c some.json --task moon", 2, r#"No task is called "moon"\. There are: gift"#),
        ("-c odd.json", 2, r#"odd\.json: "task" is not known\. Possible are site, serve"#),
        ("-c none.json", 2, r"There are no tasks in none\.json yet"),
        ("-c public.json", 2, r"example\.com is a public website[\s\S]*add --live"),
        ("-c gone.json", 2, r"There is no gone\.json"),
        ("build", 2, r"There is no unsnag\.patch\.json yet"),
        ("build --patch patch.json", 2, r"patch\.json: .*onclick"),
        ("apply", 2, r"Which folder\?"),
        ("apply nowhere", 2, "There is no folder nowhere"),
        ("apply some.json", 2, r"There is no folder some\.json"),
        ("serve -c some.json", 2, r"There is no unsnag\.patch\.json yet"),
        ("-c some.json --model openai:gpt-6", 2, "openai:gpt-6 needs a key in OPENAI_API_KEY"),
    ];
    let args = |line: &'static str| line.split(' ').filter(|w| !w.is_empty()).collect::<Vec<_>>();
    let runs = cases.map(|(line, ..)| ended(room.start(&args(line), &[("OPENAI_API_KEY", "")])));
    for ((line, code, text), r) in cases.iter().zip(join_all(runs).await) {
        assert_eq!(r.code, *code, "{line}: {}{}", r.out, r.err);
        has(if r.code == 0 { &r.out } else { &r.err }, text);
    }

    // Without any AI, it says what to do.
    let (home, nothing) = (room.dir.at("nobody"), room.dir.at("nothing"));
    let mut alone = vec![("PATH", "/usr/bin:/bin"), ("HOME", home.as_str()), ("XDG_CONFIG_HOME", nothing.as_str())];
    let names = ["PACENOTE_FAST_MODEL", "PACENOTE_MODEL", "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "ANTHROPIC_PROFILE"];
    alone.extend(names.map(|name| (name, "")));
    let none = room.run(&["-c", "some.json"], &alone).await;
    assert_eq!(none.code, 2);
    has(&none.err, r"This needs an AI\. Sign in with `ant auth login`, or set ANTHROPIC_API_KEY[\s\S]*Without an AI there is: unsnag scan");
}

#[tokio::test(flavor = "multi_thread")]
async fn scan_a_first_look_without_an_ai() {
    let room = Room::new("scan").await;
    let shape = r#"<svg width="9" height="9"></svg>"#;
    let bell =
        r#"<div class="i" onclick="1" style="width:20px;height:20px"></div><button>Send</button><a href="/b.html">More</a>"#.to_string();
    room.dir.write("files/index.html", &page_with(&bell, Look { style: ".i{cursor:pointer}", ..Look::default() }));
    room.dir.write("files/b.html", &page(&format!("<button>{shape}</button><a href=\"/\">Back</a>")));
    let names = json!({ "unsnag": 1, "fixes": [
        { "page": "*", "find": ".i", "set": { "role": "button", "aria-label": "Ring the bell" } },
        { "page": "/b.html", "find": "button", "set": { "aria-label": "Go" } },
    ] });
    room.dir.write("files/names.json", &names.to_string());
    let engine = browser();
    let look = |more: &'static [&'static str]| {
        let args: Vec<&str> = ["scan", "files", "-b", &engine].into_iter().chain(more.iter().copied()).collect();
        ended(room.start(&args, &[]))
    };
    let (a, b, c, d) = tokio::join!(
        look(&[]),
        look(&["--json", "--quiet", "--max", "2"]),
        look(&["--max", "1"]),
        look(&["--patch", "files/names.json", "--max", "0"])
    );
    assert_eq!([a.code, b.code, c.code, d.code], [0, 0, 1, 0], "{}{}{}{}", a.err, b.err, c.err, d.err);
    has(&a.out, r"^3 of 5 things one can click or fill in say what they are \(60 %\)\. The others:");
    has(&a.err, r"2 pages, [\d.]+ seconds\. Whether this really stops anybody is what `unsnag init files` finds out");
    let r = some(&b.out);
    assert_eq!((&r["controls"], &r["clear"], r["pages"].as_array().unwrap().len(), b.err.as_str()), (&json!(5), &json!(3), 2, ""));
    has(&d.out, r"^All 5 things one can click or fill in say what they are\.");
    assert_eq!(room.ai.seen().len(), 0, "no AI was asked");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_whole_run_looking_after_it_and_what_is_left_in_the_folder() {
    let room = Room::new("whole").await;
    room.shop(json!({}));
    let r = room.run(&[], &[("GITHUB_STEP_SUMMARY", &room.dir.at("summary.md"))]).await;
    assert_eq!(r.code, 0, "{}", r.err);
    has(
        &r.out,
        r"\n0 of 6 tries worked before, 6 of 6 with the fixes\.\nTasks the fixer never saw: 0 of 2 before, 2 of 2 with the fixes\.\n",
    );
    has(&r.out, r#"unsnag\.patch\.json +4 fixes, to read and to keep\n[\s\S]*<script src="/unsnag\.js"></script>, first in the head"#);
    has(&r.err, r"^3 tasks, 2 tries each\. custom:quick visits, custom:strong writes the fixes\.\nBefore +✕✕✕✕✕✕ 0 of 6, \d+ steps\n");
    has(&r.err, r"Round 1 +✓✓✓✓ 4 of 4[\s\S]*After +✓✓✓✓✓✓ 6 of 6[\s\S]*\d+ AI calls");
    let mut patch = room.json("unsnag.patch.json");
    assert_eq!(patch["fixes"].as_array().unwrap().len(), 4);
    has(&room.read("unsnag.js"), r"Save \{text:h3\} for later");
    has(&room.read(".unsnag/report.html"), "<html");
    has(&room.read("summary.md"), "6 of 6");

    // Now it is only looked after. One has to be able to trust the exit code.
    let (ok, bare, part, low) = tokio::join!(
        room.run(&["check", "--json", "--quiet"], &[]),
        room.run(&["check", "--bare", "--quiet"], &[]),
        room.run(&["check", "-t", "gift,tape"], &[]),
        room.run(&["check", "--bare", "--min", "0", "--quiet", "-t", "save"], &[])
    );
    assert_eq!([ok.code, bare.code, part.code, low.code], [0, 1, 0, 0], "{}{}{}{}", ok.err, bare.err, part.err, low.err);
    let said = some(&ok.out);
    assert_eq!((&said["ok"], said["rate"].as_f64(), said["tasks"].as_array().unwrap().len()), (&json!(true), Some(1.0), 3));
    assert_eq!((&said["stale"], ok.err.as_str()), (&json!([]), ""));
    has(
        &bare.out,
        r"✕ save {2}.*\(2/2 when the fixes were made\)\n[\s\S]*\n0 of 3 tasks work with custom:quick\. 3 worked before and do not any more\. `unsnag` looks for new fixes\.\n$",
    );
    has(&part.out, r"✓ gift[\s\S]*✓ tape[\s\S]*2 of 2 tasks work");

    // Only some of the tasks: the fixes for the whole site must not be replaced.
    let text = room.read("unsnag.patch.json");
    let part = room.run(&["--task", "gift", "--fresh", "--json"], &[]).await;
    assert_eq!(part.code, 0, "{}", part.err);
    let j = some(&part.out);
    assert!(j["files"]["patch"].as_str().unwrap().ends_with(".unsnag/unsnag.patch.json"), "{}", j["files"]);
    has(&part.err, "the fixes for the whole site stay as they were");
    assert_eq!(room.read("unsnag.patch.json"), text);

    // By hand: change the patch, then make the script again.
    patch["fixes"].as_array_mut().unwrap().retain(|f| f["find"] != add()["find"]);
    room.dir.write("unsnag.patch.json", &patch.to_string());
    let made = room.run(&["build"], &[]).await;
    has(&made.out, r"^unsnag\.js has 3 fixes and [\d.]+ KB");
    assert!(!room.read("unsnag.js").contains("in the bag"));
}

/// Another program can be faster and take the port that was free a moment ago.
#[tokio::test(flavor = "multi_thread")]
async fn a_copy_whose_port_is_taken_is_started_once_more() {
    let room = Room::new("port").await;
    let other = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let taken = other.local_addr().unwrap().port().to_string();
    let late = shop::SERVE.replace("{port}", &taken);
    room.shop(json!({ "serve": format!("[ -e first ] || {{ touch first; exec {late}; }}; exec {}", shop::SERVE) }));
    let r = room.run(&["check", "--bare", "--min", "0", "--quiet", "-t", "save"], &[]).await;
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert!(room.dir.0.join("first").exists());

    let alone = room.run(&["demo-shop", "--port", &taken], &[]).await;
    assert_eq!(alone.code, 2);
    has(&alone.err, &format!(r"Port {taken} is already in use\. Choose another one with --port\."));
}

/// The same as Ctrl+C
#[cfg(unix)]
async fn interrupt(child: &Child) {
    let id = child.id().unwrap().to_string();
    assert!(Command::new("kill").args(["-INT", &id]).status().await.unwrap().success());
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn serve_shows_the_site_with_the_fixes_and_leaves_nothing_behind() {
    let room = Room::new("served").await;
    room.shop(json!({}));
    room.dir.write("unsnag.patch.json", &json!({ "unsnag": 1, "fixes": [heart()] }).to_string());
    let wrong = room.run(&["serve", "--port", "0"], &[]).await;
    assert_eq!(wrong.code, 2);
    has(&wrong.err, "--port needs a whole number from 1 to 65535");
    let mut child = room.start(&["serve"], &[]);
    let (mut out, mut err) = (BufReader::new(child.stdout.take().unwrap()).lines(), child.stderr.take().unwrap());
    let url = out.next_line().await.unwrap().expect("an address");
    has(&url, r"^http://127\.0\.0\.1:\d+$");
    let html = reqwest::get(&url).await.unwrap().text().await.unwrap();
    has(html.get(..200).unwrap(), r"<head><script>/\*! Made with Unsnag");
    interrupt(&child).await;
    assert_eq!(child.wait().await.unwrap().code(), Some(0));
    let mut said = String::new();
    err.read_to_string(&mut said).await.unwrap();
    let own = js::re(r"This is (http:\S+) with 1 fix", "").captures(&said).expect(&said)[1].to_string();
    assert!(reqwest::get(&url).await.is_err());
    assert!(reqwest::get(&own).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn apply_shows_what_it_would_change_and_changes_it_only_when_told_to() {
    let room = Room::new("apply").await;
    let html = page(r#"<button class="s"><svg width="9" height="9"></svg></button>"#);
    room.dir.write("out/index.html", &html);
    let patch = json!({ "unsnag": 1, "fixes": [{ "page": "*", "find": ".s", "set": { "aria-label": "Search" } }] });
    room.dir.write("unsnag.patch.json", &patch.to_string());
    let a = room.run(&["apply", "out", "-b", &browser()], &[]).await;
    has(
        &a.out,
        r#"index\.html\n +1 {2}<button class="s"> +aria-label="Search"\n\n1 change in 1 file\. Nothing is written yet, --write does it\."#,
    );
    assert_eq!(room.read("out/index.html"), html);
    let b = room.run(&["apply", "out", "--write", "-b", &browser()], &[]).await;
    has(&b.out, "all written");
    assert_eq!(room.read("out/index.html"), html.replace(r#"<button class="s">"#, r#"<button class="s" aria-label="Search">"#));
}

/// Not a test, but the shop for the next one. Whoever tries the tasks out has good eyes, but in here goes only by names. So the switch has one.
#[tokio::test]
#[ignore = "a server that another test starts"]
async fn a_shop_with_names() {
    let Some(port) = std::env::args().next_back().and_then(|port| port.parse().ok()) else { return };
    let shop = unsnag::shop::shop();
    let _server = Server::on(
        port,
        Arc::new(move |q| {
            let said = shop(q);
            Box::pin(async move {
                let (head, body) = said.await.into_parts();
                let text = String::from_utf8(body.collect().await.unwrap().to_bytes().to_vec()).unwrap();
                let (bare, named) = (r#"data-do="gift"></div>"#, r#"data-do="gift" role="switch" aria-label="Wrap it as a gift"></div>"#);
                // It stands in the page, and in the JSON that the page asks for when something was pressed.
                let text = text.replace(bare, named).replace(&bare.replace('"', "\\\""), &named.replace('"', "\\\""));
                let kind = head.headers["content-type"].to_str().unwrap().to_string();
                answer(head.status.as_u16(), &kind, text)
            })
        }),
    )
    .await
    .unwrap();
    std::future::pending().await
}

#[tokio::test(flavor = "multi_thread")]
async fn init_writes_unsnag_json_and_keeps_what_is_there() {
    let room = Room::new("init").await;
    let serve = format!("\"{}\" --ignored --exact a_shop_with_names {{port}}", std::env::current_exe().unwrap().display());
    // As the planner has to write them: everything is there, and empty if it is not needed.
    let full = |task: Value, name: &str, text: &[&str]| {
        let mut done = json!({ "at": "", "text": text, "not": [], "url": "", "answer": "", "js": "" });
        if text.is_empty() {
            done["js"] = task["done"]["js"].clone();
        }
        json!({ "name": name, "goal": task["goal"], "start": task["start"].as_str().unwrap_or("/"), "done": done })
    };
    let plan = |list: Vec<Value>| room.plans.lock().unwrap().push_back(json!(list));
    plan(vec![full(gift(), "gift", &[]), full(save(), "odd", &["Shop"])]);
    plan(vec![]);
    let engine = browser();
    let a = room.run(&["init", &serve, "--count", "2", "-b", &engine], &[]).await;
    assert_eq!(a.code, 0, "{}", a.err);
    has(
        &a.out,
        r"^\n1 task in unsnag\.json\. An AI has done each of them once, and the check at the end was right:\n {2}gift {3}Have my things wrapped as a gift\.\n\nLeft out, because nobody could do them or the check was wrong:\n {2}odd: the check is passed by a page that nobody has touched\n",
    );
    let mut made = room.json("unsnag.json");
    has(made.as_object_mut().unwrap().shift_remove("$schema").unwrap().as_str().unwrap(), r"schema\.json$");
    let task = json!({ "name": "gift", "start": "/bag", "goal": gift()["goal"], "done": gift()["done"] });
    assert_eq!(made, json!({ "serve": serve, "browser": engine, "tasks": [task] }));

    // Once more: what is there stays, and the planner knows it.
    room.plans.lock().unwrap().clear();
    plan(vec![full(gift(), "wrap", &[])]);
    let b = room.run(&["init", "--json", "--quiet", "--tries", "1"], &[]).await;
    assert_eq!(b.code, 0, "{}", b.err);
    let names = |all: &Value| all["tasks"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!((names(&some(&b.out)), b.err.as_str()), (vec!["wrap".to_string()], ""));
    let now = room.json("unsnag.json");
    assert_eq!((names(&now), &now["tries"]), (vec!["gift".to_string(), "wrap".to_string()], &json!(1)));
    let seen = room.ai.seen();
    let asked = seen.iter().rfind(|q| q.system.starts_with("You plan")).unwrap();
    has(&asked.text, r"THESE TASKS EXIST ALREADY\. Write other ones:\n- Have my things wrapped");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ctrl_c_ends_a_run_at_once_and_stops_every_copy_of_the_site() {
    let room = Room::new("stopped").await;
    // The shops of this test have a name of their own, so that they can be found.
    let marked = format!("marked-{}", std::process::id());
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_unsnag"), room.dir.0.join(&marked)).unwrap();
    let mut task = gift();
    task["goal"] = json!("Wait for something that never ends.");
    room.shop(json!({ "serve": format!("./{marked} demo-shop --port {{port}}"), "tasks": [task] }));
    let left = async || Command::new("pgrep").args(["-f", &format!("{marked} demo-shop")]).output().await.unwrap().stdout;
    let child = room.start(&[], &[]);
    let begun = Instant::now();
    while room.ai.seen().is_empty() && begun.elapsed() < Duration::from_secs(20) {
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(!left().await.is_empty(), "no shop is running, so nothing would be found out here");
    let t = Instant::now();
    interrupt(&child).await;
    let r = ended(child).await;
    assert_eq!(r.code, 130, "{}", r.err);
    has(&r.err, "Stopping…");
    assert!(t.elapsed() < Duration::from_secs(3), "{:?}", t.elapsed());
    assert_eq!(String::from_utf8(left().await).unwrap(), "");
}
