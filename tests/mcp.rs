//! The server for coding agents, spoken to over stdin and stdout like any other program does it.

mod fake;
mod folder;
mod site;

use fake::Fake;
use folder::Folder;
use pacenote::js;
use serde_json::{Value, json};
use site::{Look, page, page_with};
use std::collections::VecDeque;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

#[track_caller]
fn has(text: &str, pattern: &str) {
    assert!(js::re(pattern, "").is_match(text), "{pattern} is not in this:\n{text}");
}

/// What the visitor does next, once it has seen the page
type Line = Box<dyn Fn(&str) -> String + Send>;

fn says(text: &'static str) -> Line {
    Box::new(move |_| text.into())
}

/// The AI that the program asks. It follows a script, and then gives up.
struct Brain {
    ai: Fake,
    script: Arc<Mutex<VecDeque<Line>>>,
    /// what the judge says
    verdict: Arc<Mutex<&'static str>>,
}

impl Brain {
    async fn new() -> Brain {
        let script: Arc<Mutex<VecDeque<Line>>> = Arc::default();
        let verdict = Arc::new(Mutex::new(r#"{"ok":true,"why":"it is there"}"#));
        let (lines, judge) = (script.clone(), verdict.clone());
        let ai = Fake::start(move |q: &fake::Asked| {
            if q.system.starts_with("You check") {
                return judge.lock().unwrap().to_string();
            }
            let line = lines.lock().unwrap().pop_front();
            line.map_or_else(|| "fail there is no way".into(), |f| f(&q.text))
        });
        Brain { ai: ai.await, script, verdict }
    }

    fn plays(&self, lines: impl IntoIterator<Item = Line>) {
        *self.script.lock().unwrap() = lines.into_iter().collect();
    }
}

/// The running program
struct Program {
    child: Child,
    input: Option<ChildStdin>,
    output: Lines<BufReader<ChildStdout>>,
    id: u64,
    /// what it has told on the way
    steps: Vec<String>,
}

impl Program {
    fn start(brain: &Brain, dir: &Folder, env: &[(&str, &str)]) -> Program {
        let mut child = Command::new(env!("CARGO_BIN_EXE_unsnag"))
            .args(["mcp", "--browser", &std::env::var("TEST_BROWSER").unwrap_or_else(|_| "lightpanda".into())])
            .current_dir(&dir.0)
            .env("PACENOTE_HOME", dir.at("home"))
            .env("PACENOTE_BASE_URL", format!("{}/v1", brain.ai.url))
            .env("PACENOTE_FAST_MODEL", "custom:quick")
            .env("PACENOTE_MODEL", "custom:strong")
            .envs(env.iter().copied())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let (input, output) = (child.stdin.take(), BufReader::new(child.stdout.take().unwrap()).lines());
        Program { child, input, output, id: 0, steps: Vec::new() }
    }

    async fn ask(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let line = json!({ "jsonrpc": "2.0", "id": self.id, "method": method, "params": params });
        self.input.as_mut().unwrap().write_all(format!("{line}\n").as_bytes()).await.unwrap();
        loop {
            let line = self.output.next_line().await.unwrap().expect("the program has ended");
            let mut m: Value = serde_json::from_str(&line).unwrap();
            if m["id"] == self.id {
                return m["result"].take();
            }
            self.steps.push(m["params"]["message"].as_str().unwrap().into());
        }
    }

    async fn tools(&mut self) -> Vec<String> {
        let r = self.ask("tools/list", json!({})).await;
        r["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().into()).collect()
    }

    /// What a tool says, and whether that is an error
    async fn call(&mut self, name: &str, args: Value) -> (String, bool) {
        let r = self.ask("tools/call", json!({ "name": name, "arguments": args, "_meta": { "progressToken": "x" } })).await;
        (r["content"][0]["text"].as_str().unwrap().into(), r["isError"] == true)
    }

    /// Hangs up. Returns how the program ended.
    async fn end(mut self) -> i32 {
        self.input = None;
        self.child.wait().await.unwrap().code().unwrap()
    }
}

fn shop() -> String {
    let body = "<h1>Tea</h1><p>Mint tea</p><div class=\"heart\" onclick=\"document.querySelector('p').textContent = 'Mint tea is saved'\">♥</div><label>Name <input></label>";
    page_with(body, Look { style: ".heart{cursor:pointer}", ..Look::default() })
}

/// The number that something has in what the visitor sees.
fn number(text: &str, what: &str) -> String {
    js::re(&format!(r"{what}[^\n]*\[ref=(\d+)\]"), "").captures(text).unwrap()[1].into()
}

#[test]
fn says_what_it_is_and_offers_only_what_works_without_an_ai_if_there_is_none() {
    site::run(async {
        let (brain, dir) = (Brain::new().await, Folder::new("mcp-about"));
        let mut p = Program::start(&brain, &dir, &[]);
        let hello = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } });
        let r = p.ask("initialize", hello).await;
        assert_eq!((&r["serverInfo"]["name"], &r["protocolVersion"]), (&json!("unsnag"), &json!("2025-06-18")));
        has(r["instructions"].as_str().unwrap(), "call `scan`");
        assert_eq!(p.tools().await, ["scan", "try_task"]);
        has(&p.call("scan", json!({})).await.0, "^Something is missing: `site`");
        assert_eq!(p.end().await, 0);
        let none = [("PACENOTE_FAST_MODEL", "openai:none"), ("PACENOTE_MODEL", "openai:none"), ("OPENAI_API_KEY", "")];
        let mut alone = Program::start(&brain, &dir, &none);
        assert_eq!(alone.tools().await, ["scan"]);
        alone.end().await;
    });
}

#[test]
fn scan_says_what_is_unclear_and_what_to_write_instead_for_an_address_and_for_a_folder() {
    site::run(async {
        let (brain, dir) = (Brain::new().await, Folder::new("mcp-scan"));
        let s = site::site().page("/", shop()).start().await;
        let mut p = Program::start(&brain, &dir, &[]);
        dir.write("files/index.html", &shop());
        for at in [s.url.clone(), dir.at("files"), "files".into()] {
            let (text, bad) = p.call("scan", json!({ "site": at })).await;
            assert!(!bad, "{text}");
            has(&text, r"^1 of 2 things one can click or fill in say what they are, on 1 page: /\n");
            has(&text, r#"Can be clicked, but nothing says so\. Make it a real <button>.*\n- 1 × div\.heart, on /: <div class="heart""#);
        }
        dir.write("files/index.html", &page("<button>Buy</button>"));
        let (text, _) = p.call("scan", json!({ "site": "files" })).await;
        has(&text, "^Everything one can click or fill in says what it is, all 1 thing on 1 page");
        p.end().await;
    });
}

#[test]
fn it_never_starts_a_command() {
    site::run(async {
        let (brain, dir) = (Brain::new().await, Folder::new("mcp-command"));
        dir.write("project/package.json", r#"{ "scripts": { "dev": "touch started && vite" } }"#);
        std::fs::create_dir_all(dir.at("empty")).unwrap();
        let mut p = Program::start(&brain, &dir, &[]);
        let (text, bad) = p.call("scan", json!({ "site": dir.at("project") })).await;
        assert!(bad);
        has(&text, r"has to be started first, it looks like this does it: npm run dev\. Then give its address");
        let (text, _) = p.call("try_task", json!({ "site": format!("touch {}", dir.at("project/started")), "task": "x" })).await;
        has(&text, r"has to be started first\. Then give its address");
        has(&p.call("scan", json!({ "site": "empty" })).await.0, r"no index\.html.*Start the site and give its address\.$");
        assert!(!dir.0.join("project/started").exists());
        p.end().await;
    });
}

#[test]
fn try_task_shows_every_step_and_why_it_did_not_work() {
    site::run(async {
        let (brain, dir) = (Brain::new().await, Folder::new("mcp-try"));
        let s = site::site().page("/", shop()).start().await;
        let mut p = Program::start(&brain, &dir, &[]);
        let task = |more: Value| {
            let mut all = json!({ "site": s.url, "task": "Save the mint tea" });
            all.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            all
        };
        let heart: Line = Box::new(|t| format!("click {}", number(&t[t.find("Mint tea").unwrap()..], "generic")));
        brain.plays([heart, says("done It is saved")]);
        let (text, bad) = p.call("try_task", task(json!({ "text": "Mint tea is saved" }))).await;
        assert!(!bad, "{text}");
        has(&text, r"^It worked\.\n\nTHE AGENT did it in 2 steps\n1\. clicked .*\nIts answer: It is saved\n");
        has(&text, r"NOT CLEAR on the pages they saw, 1 thing of 2:\n\nCan be clicked");
        assert!(!text.contains("THE LAST PAGE"));
        has(&p.steps.join("\n"), "^clicked ");

        brain.plays([says("fail I cannot find a way to save it"), says("fail I cannot find a way to save it")]);
        let (text, _) = p.call("try_task", task(json!({ "tries": 2 }))).await;
        has(&text, r"^It worked for 0 of 2 agents\.\n\nAGENT 1 failed after 1 step: I cannot find a way to save it\n");
        has(&text, r#"THE LAST PAGE, /, as an agent reads it:\n"""\n[\s\S]*Mint tea"#);

        // Without words to look for, another AI looks at the result.
        *brain.verdict.lock().unwrap() = r#"{"ok":false,"why":"nothing is saved"}"#;
        brain.plays([says("done It is saved")]);
        let (text, _) = p.call("try_task", task(json!({}))).await;
        has(&text, r"^It did not work\.\n\nTHE AGENT failed after 1 step: nothing is saved\n");
        // Words that are there from the start prove nothing.
        let (text, bad) = p.call("try_task", task(json!({ "text": "Mint tea" }))).await;
        assert!(bad);
        has(&text, "can be read before anybody has done anything");
        p.end().await;
    });
}
