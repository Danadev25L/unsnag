//! The GitHub Action, with a repository on this computer and a stand-in for GitHub.
#![cfg(unix)]

mod fake;
mod folder;
mod shop;

use fake::Fake;
use folder::Folder;
use pacenote::js;
use serde_json::{Value, json};
use shop::{add, gift, goes, heart, more, save, tape, wrap, wrote};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// In place of the `gh` command: writes down what it was asked, and knows no pull request until it has made one.
const GH: &str = r#"#!/bin/sh
cd "$(dirname "$0")/../asked" || exit 9
n=$(ls | wc -l | tr -d ' ')
mkdir "$n"
printf '%s\n' "$@" > "$n/args"
printf '%s' "$GH_TOKEN" > "$n/token"
for a in "$@"; do
  if [ "$before" = --body-file ]; then cp "$a" "$n/body"; fi
  before="$a"
done
case "$2" in
  list) if grep -qx create */args; then echo '[{"url":"https://github.com/some/shop/pull/7"}]'; else echo '[]'; fi ;;
  create) echo https://github.com/some/shop/pull/7 ;;
esac
"#;

#[track_caller]
fn has(text: &str, pattern: &str) {
    assert!(js::re(pattern, "").is_match(text), "{pattern} is not in this:\n{text}");
}

fn read(file: impl AsRef<Path>) -> String {
    let file = file.as_ref();
    fs::read_to_string(file).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
}

/// A question to GitHub
struct Asked {
    args: Vec<String>,
    body: String,
    token: String,
}

/// What came of a run on GitHub
struct Ran {
    code: i32,
    log: String,
    output: String,
    summary: String,
}

/// A computer of GitHub, and an AI that knows the shop
struct Room {
    dir: Folder,
    ai: Fake,
    /// What the fixer knows
    ideas: Arc<Mutex<Vec<Value>>>,
}

impl Room {
    async fn new(name: &str) -> Room {
        let ideas: Arc<Mutex<Vec<Value>>> = Arc::default();
        let list = ideas.clone();
        let ai = Fake::start(move |q: &fake::Asked| {
            let fixes: Value = list.lock().unwrap().iter().map(wrote).collect();
            match q.system.as_str() {
                s if s.starts_with("You operate") => goes(&q.text),
                s if s.starts_with("You help AI agents") => json!({ "drop": [], "fixes": fixes }).to_string(),
                _ => json!({ "wrong": [] }).to_string(),
            }
        });
        let dir = Folder::new(&format!("action-{name}"));
        for sub in ["tmp", "asked"] {
            fs::create_dir_all(dir.at(sub)).unwrap();
        }
        let gh = dir.write("bin/gh", GH);
        fs::set_permissions(gh, fs::Permissions::from_mode(0o755)).unwrap();
        Room { dir, ai: ai.await, ideas }
    }

    fn knows(&self, fixes: impl IntoIterator<Item = Value>) {
        *self.ideas.lock().unwrap() = fixes.into_iter().collect();
    }

    fn env(&self) -> Vec<(&'static str, String)> {
        let fixed = [
            ("RUNNER_TEMP", ""),
            ("PACENOTE_FAST_MODEL", "custom:quick"),
            ("PACENOTE_MODEL", "custom:strong"),
            ("NO_COLOR", "1"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GITHUB_EVENT_NAME", "schedule"),
            ("GITHUB_REF_NAME", "main"),
            ("GITHUB_REF_TYPE", "branch"),
            ("GITHUB_RUN_ID", "42"),
            ("GITHUB_SERVER_URL", "https://github.com"),
            ("GITHUB_REPOSITORY", "some/shop"),
            ("UNSNAG_DIRECTORY", "web"),
            ("UNSNAG_TOKEN", "a-token"),
        ];
        let mut all: Vec<_> = fixed.map(|(k, v)| (k, v.to_string())).into();
        all.extend([
            ("PATH", format!("{}:{}", self.dir.at("bin"), std::env::var("PATH").unwrap())),
            ("TMPDIR", self.dir.at("tmp")),
            ("PACENOTE_HOME", self.dir.at("home")),
            ("PACENOTE_BASE_URL", format!("{}/v1", self.ai.url)),
            ("GIT_CONFIG_GLOBAL", self.dir.at("gitconfig")),
        ]);
        all
    }

    fn git(&self, cwd: impl AsRef<Path>, args: &[&str]) -> String {
        let me = [
            ("GIT_AUTHOR_NAME", "x"),
            ("GIT_AUTHOR_EMAIL", "x@example.com"),
            ("GIT_COMMITTER_NAME", "x"),
            ("GIT_COMMITTER_EMAIL", "x@example.com"),
        ];
        let r = std::process::Command::new("git").args(args).current_dir(cwd).envs(self.env()).envs(me).output().unwrap();
        assert!(r.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&r.stderr));
        String::from_utf8(r.stdout).unwrap().trim().into()
    }

    /// A repository with the shop in it, and fixes that worked once. Returns the one on GitHub and the copy of it.
    fn repository(&self, name: &str, fixes: &[Value]) -> (PathBuf, PathBuf) {
        let (origin, to) = (self.dir.0.join(format!("{name}.git")), self.dir.0.join(name));
        let far = origin.to_str().unwrap();
        self.git(&self.dir.0, &["init", "--quiet", "--bare", "-b", "main", far]);
        self.git(&self.dir.0, &["init", "--quiet", "-b", "main", name]);
        self.git(&to, &["remote", "add", "origin", far]);
        let browser = std::env::var("TEST_BROWSER").unwrap_or_else(|_| "lightpanda".into());
        let tasks = json!([save(), gift(), tape()]);
        let config = json!({ "serve": shop::SERVE, "browser": browser, "tries": 1, "rounds": 1, "tasks": tasks });
        let proof = json!({ "tasks": { "save": ["0/3", "3/3"], "gift": ["0/3", "3/3"], "tape": ["0/3", "3/3"] } });
        self.dir.write(&format!("{name}/web/unsnag.json"), &config.to_string());
        self.dir.write(&format!("{name}/web/unsnag.patch.json"), &json!({ "unsnag": 1, "proof": proof, "fixes": fixes }).to_string());
        self.git(&to, &["add", "."]);
        self.git(&to, &["commit", "--quiet", "-m", "A shop"]);
        self.git(&to, &["push", "--quiet", "origin", "main"]);
        self.dir.write(&format!("{name}/other.txt"), "made by a build, and nobody has asked for it in a pull request");
        (origin, to)
    }

    async fn action(&self, cwd: &Path, inputs: &[(&str, &str)]) -> Ran {
        let (output, summary) = (self.dir.write("output.txt", ""), self.dir.write("summary.md", ""));
        let r = tokio::process::Command::new(env!("CARGO_BIN_EXE_unsnag"))
            .arg("action")
            .current_dir(cwd)
            .envs(self.env())
            .envs([("GITHUB_OUTPUT", &output), ("GITHUB_STEP_SUMMARY", &summary)])
            .envs(inputs.iter().copied())
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true)
            .output()
            .await
            .unwrap();
        let log = String::from_utf8([r.stdout, r.stderr].concat()).unwrap();
        Ran { code: r.status.code().unwrap_or(-1), log, output: read(output), summary: read(summary) }
    }

    /// Everything that GitHub was asked so far
    fn asked(&self) -> Vec<Asked> {
        let one = |n: usize| {
            let at = self.dir.0.join(format!("asked/{n}"));
            let args = read(at.join("args")).lines().map(|a| if a.ends_with("body.md") { "BODY".into() } else { a.to_string() }).collect();
            Asked { args, body: fs::read_to_string(at.join("body")).unwrap_or_default(), token: read(at.join("token")) }
        };
        (0..fs::read_dir(self.dir.at("asked")).unwrap().count()).map(one).collect()
    }
}

fn finds(fixes: &[Value]) -> Vec<&str> {
    let mut all: Vec<_> = fixes.iter().map(|f| f["find"].as_str().unwrap()).collect();
    all.sort_unstable();
    all
}

#[tokio::test(flavor = "multi_thread")]
async fn fix_finds_out_what_broke_repairs_it_and_opens_a_pull_request() {
    let room = Room::new("fix").await;
    // One of the fixes does not fit any more.
    let mut old = wrap();
    old["find"] = json!(".switch[data-do=\"gift\"]");
    let (origin, to) = room.repository("shop", &[heart(), old, more()]);
    // On a pull request it only tries.
    let fix = ("UNSNAG_COMMAND", "fix");
    let only = room.action(&to, &[fix, ("GITHUB_EVENT_NAME", "pull_request")]).await;
    assert_eq!(only.code, 1, "{}", only.log);
    has(&only.log, "On a pull request, fix only checks");
    has(
        &only.summary,
        r"### Unsnag: 2 of 3 tasks work[\s\S]*\| ❌ \| gift[\s\S]*3/3 when the fixes were made[\s\S]*1 fix finds nothing any more",
    );
    assert_eq!(only.output, "");

    let all = [heart(), wrap(), more(), add()];
    room.knows(all.clone());
    let r = room.action(&to, &[fix]).await;
    assert_eq!(r.code, 0, "{}", r.log);
    has(&r.log, "Something does not work any more, so new fixes are looked for");
    has(&r.output, r"^report=\S+web/\.unsnag\npull-request=https://github\.com/some/shop/pull/7\n$");
    has(&r.summary, r"2 of 3 tasks work[\s\S]*### Unsnag: 0 → 3 of 3 tries work");
    let asked = room.asked();
    let [list, create] = &asked[..] else { panic!("{} questions", asked.len()) };
    assert_eq!(list.args[..4], ["pr", "list", "--head", "unsnag/fixes"]);
    let wanted = ["pr", "create", "--head", "unsnag/fixes", "--base", "main", "--title", "New fixes for AI agents", "--body-file", "BODY"];
    assert_eq!(create.args, wanted);
    assert_eq!(create.token, "a-token");
    has(
        &create.body,
        r"^3 of 3 tries work with these fixes, 0 without any\.\n\n### Unsnag: 0 → 3 of 3[\s\S]*\[this run\]\(https://github\.com/some/shop/actions/runs/42\)",
    );

    // Only the two files are in it, and the old fix is gone.
    assert_eq!(room.git(&origin, &["diff", "--name-only", "main", "unsnag/fixes"]), "web/unsnag.js\nweb/unsnag.patch.json");
    let head = room.git(&origin, &["log", "-1", "--format=%an: %s", "unsnag/fixes"]);
    assert_eq!(head, "github-actions[bot]: New fixes for AI agents");
    let patch: Value = serde_json::from_str(&room.git(&origin, &["show", "unsnag/fixes:web/unsnag.patch.json"])).unwrap();
    assert_eq!(finds(patch["fixes"].as_array().unwrap()), finds(&all));
    assert_eq!(patch["proof"]["tasks"]["gift"], json!(["0/1", "1/1"]));

    // Nobody has merged it yet, and it is found out once more: the same pull request, up to date.
    room.git(&to, &["switch", "--quiet", "main"]);
    let again = room.action(&to, &[fix]).await;
    assert_eq!(again.code, 0, "{}", again.log);
    has(&again.log, "pull/7 is up to date");
    let asked = room.asked();
    assert_eq!(asked[asked.len() - 1].args, ["pr", "edit", "https://github.com/some/shop/pull/7", "--body-file", "BODY"]);

    // Merged: everything works, so there is nothing to do.
    room.git(&to, &["switch", "--quiet", "unsnag/fixes"]);
    let fine = room.action(&to, &[fix]).await;
    assert_eq!((fine.code, fine.output.as_str(), room.asked().len()), (0, "", asked.len()), "{}", fine.log);
    has(&fine.summary, "3 of 3 tasks work");
    let left = fs::read_dir(room.dir.at("tmp")).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap());
    assert_eq!(left.filter(|name| name.starts_with("unsnag")).collect::<Vec<_>>(), Vec::<String>::new());
}

#[tokio::test(flavor = "multi_thread")]
async fn what_cannot_be_repaired_is_said_and_not_forgotten_next_time() {
    let room = Room::new("sad").await;
    let (_, to) = room.repository("sad", &[heart(), more()]);
    room.knows([heart(), more(), add()]);
    let r = room.action(&to, &[("UNSNAG_COMMAND", "fix")]).await;
    assert_eq!(r.code, 1, "{}", r.log);
    has(&r.log, "Still not working: gift");
    let patch: Value = serde_json::from_str(&read(to.join("web/unsnag.patch.json"))).unwrap();
    assert_eq!(patch["proof"]["tasks"]["gift"], json!(["0/1", "0/1"]));
    assert_eq!(patch["proof"]["lost"], json!({ "gift": "3/3" }));
    let next = room.action(&to, &[("UNSNAG_COMMAND", "check")]).await;
    assert_eq!(next.code, 1, "{}", next.log);
    has(&next.summary, r"❌ \| gift[\s\S]*3/3 when the fixes were made");
}

#[tokio::test(flavor = "multi_thread")]
async fn scan_needs_no_ai_options_are_passed_on_and_wrong_inputs_are_named() {
    let room = Room::new("scan").await;
    let html =
        r#"<!doctype html><title>x</title><button><svg width="9" height="9"></svg></button><button>Send</button><b id="z">```</pre></b>"#;
    room.dir.write("files/web/index.html", html);
    let browser = std::env::var("TEST_BROWSER").unwrap_or_else(|_| "lightpanda".into());
    room.dir.write("files/web/unsnag.json", &json!({ "folder": ".", "browser": browser }).to_string());
    let to = room.dir.0.join("files");
    let scan = ("UNSNAG_COMMAND", "scan");
    let a = room.action(&to, &[scan, ("UNSNAG_ARGS", "--max 0")]).await;
    let b = room.action(&to, &[scan, ("UNSNAG_ARGS", "--max \"1\"")]).await;
    let c = room.action(&to, &[("UNSNAG_COMMAND", "serve")]).await;
    let d = room.action(&to, &[("UNSNAG_DIRECTORY", "nowhere")]).await;
    assert_eq!([a.code, b.code, c.code, d.code], [1, 0, 2, 2], "{}{}{}{}", a.log, b.log, c.log, d.log);
    has(
        &a.summary,
        r"^### Unsnag: 1 of 2 things say what they are\n\n<pre>1 of 2 things one can click[\s\S]*&lt;button&gt;[\s\S]*</pre>\n$",
    );
    has(&c.log, r#"::error title=Unsnag::"command" can be check, fix, scan, not "serve"\."#);
    has(&d.log, "There is no folder nowhere");
    assert_eq!(room.ai.seen().len(), 0);
}
