//! unsnag.json: which site, and what people come to do there.
//!
//! ```json
//! {
//!   "serve": "node server.js --port {port}",
//!   "tasks": [
//!     { "goal": "Put two blue mugs into the cart", "done": { "at": "/cart", "text": "Blue mug × 2" } },
//!     { "goal": "Save the green tea for later", "done": "The wish list shows the green tea" }
//!   ]
//! }
//! ```

use crate::source::Source;
use crate::{json, path};
use pacenote::engine::Engine;
use pacenote::{Error, Result, ai, guard, js};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use url::Url;

pub const KEYS: [&str; 22] = [
    "site", "serve", "folder", "keep", "reset", "enter", "cwd", "hosts", "tasks", "tries", "rounds", "steps", "parallel", "maxCost",
    "model", "also", "fixer", "judge", "browser", "patch", "out", "$schema",
];
pub const TASK: [&str; 5] = ["name", "goal", "start", "done", "hold"];
pub const DONE: [&str; 7] = ["at", "text", "not", "url", "js", "answer", "see"];

/// How to tell that it worked. All parts of it have to be true. If only a sentence was given, it is in `see`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    /// open this path first
    pub at: Option<String>,
    /// has to be readable on the page
    pub text: Vec<String>,
    /// must not be readable on the page
    pub not: Vec<String>,
    /// path the visitor has to be on, * stands for anything
    pub url: Option<String>,
    /// JavaScript that has to be true on the page
    pub js: Option<String>,
    /// has to be part of the answer. /.../ is a regular expression
    pub answer: Option<String>,
    /// a sentence that has to be true, checked by an AI from what people can read on the page
    pub see: Option<String>,
    /// Can it be checked without an AI, and without an answer?
    pub exact: bool,
}

/// What a person would ask an AI agent to do, and how to tell that it worked.
///
/// Made from its JSON: `Task::from(json!({"goal": "Buy it", "done": {"text": "Thank you"}}))`.
/// Written down again it is the same JSON, with the keys in the same order.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(from = "Value")]
pub struct Task {
    pub name: String,
    pub goal: String,
    /// path to begin at, empty if not set
    pub start: String,
    pub done: Done,
    /// a task that only counts at the end and is never shown to the AI that writes the fixes
    pub hold: bool,
    raw: Value,
}

impl From<&Value> for Done {
    fn from(done: &Value) -> Done {
        let set = |x: &&Value| json::truthy(Some(x));
        if !done.is_object() {
            return Done { see: done.as_str().filter(|s| !s.is_empty()).map(String::from), ..Default::default() };
        }
        let word = |name: &str| done.get(name).filter(set).map(|x| json::said(Some(x)));
        let list = |name: &str| match done.get(name) {
            None => Vec::new(),
            Some(Value::Array(all)) => all.iter().map(|x| json::said(Some(x))).collect(),
            Some(x) => vec![json::said(Some(x))],
        };
        let answer = done.get("answer").map(|x| json::said(Some(x)));
        let exact = word("see").is_none() && answer.is_none() && ["js", "text", "not"].iter().any(|name| json::truthy(done.get(name)));
        Done { at: word("at"), text: list("text"), not: list("not"), url: word("url"), js: word("js"), answer, see: word("see"), exact }
    }
}

impl From<Value> for Task {
    fn from(raw: Value) -> Task {
        let word = |name: &str| json::said(raw.get(name));
        let (name, goal, start, done) = (word("name"), word("goal"), word("start"), Done::from(&raw["done"]));
        Task { name, goal, start, done, hold: json::truthy(raw.get("hold")), raw }
    }
}

impl Task {
    /// The task as JSON, the way it was written.
    pub fn raw(&self) -> &Value {
        &self.raw
    }
}

impl Serialize for Task {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.raw.serialize(s)
    }
}

/// Everything about one website, with all that was not set filled in. An empty text means: not set.
///
/// For a site without a file: `Config { site: "http://localhost:3000".into(), ..Default::default() }`.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// address of a running site, without the slash at the end
    pub site: String,
    /// path the site begins at, "/" if the address says nothing else
    pub front: String,
    /// it is a public website, and somebody has said that this is fine
    pub live: bool,
    /// command that starts a copy of the site. {port} is filled in, and PORT is set
    pub serve: String,
    /// folder with the finished files of a static site
    pub folder: String,
    /// use one copy for all tries instead of a fresh one each time
    pub keep: bool,
    /// path to open, or command to run, that puts the site back to the start
    pub reset: String,
    /// JavaScript that runs on the first page before every visit, for example to log in
    pub enter: String,
    /// folder for these commands
    pub cwd: PathBuf,
    /// other websites that belong to this one, such as the one for paying. Visitors go nowhere else
    pub hosts: Vec<String>,
    pub tasks: Vec<Task>,
    /// tries per task
    pub tries: usize,
    /// how often the fixes may be improved
    pub rounds: usize,
    /// steps a visitor may take
    pub steps: usize,
    /// visitors at the same time
    pub parallel: usize,
    /// no new round is started once this many dollars are spent. 0 means there is no limit
    pub max_cost: f64,
    /// the AI that visits
    pub model: String,
    /// other AIs that visit before and after, to see that the fixes help them as well
    pub also: Vec<String>,
    /// the AI that writes the fixes
    pub fixer: String,
    /// the AI that reads the results
    pub judge: String,
    /// what the visitors use
    pub browser: Option<Engine>,
    /// where the fixes are kept
    pub patch: PathBuf,
    /// folder for the results
    pub out: PathBuf,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            site: String::new(),
            front: "/".into(),
            live: false,
            serve: String::new(),
            folder: String::new(),
            keep: false,
            reset: String::new(),
            enter: String::new(),
            cwd: PathBuf::from("."),
            hosts: Vec::new(),
            tasks: Vec::new(),
            tries: 3,
            rounds: 3,
            steps: 20,
            parallel: 6,
            max_cost: 0.0,
            model: String::new(),
            also: Vec::new(),
            fixer: String::new(),
            judge: String::new(),
            browser: None,
            patch: PathBuf::new(),
            out: PathBuf::from(".unsnag"),
        }
    }
}

/// Which AI does what.
#[derive(Clone, Debug, PartialEq)]
pub struct Minds {
    pub model: String,
    pub fixer: String,
    pub judge: String,
}

/// Somebody who has only one uses it for everything. An empty text means: not set.
pub fn minds(model: &str, fixer: &str, judge: &str) -> Minds {
    let or = |name: &str, other: &str| if name.is_empty() { other.to_string() } else { name.to_string() };
    let model = or(model, &ai::fast());
    let strong = Some(ai::strong()).filter(|s| ai::usable(s)).unwrap_or_else(|| model.clone());
    Minds { fixer: or(fixer, &strong), judge: or(judge, &strong), model }
}

impl Config {
    /// Which AI does what
    pub fn minds(&self) -> Minds {
        minds(&self.model, &self.fixer, &self.judge)
    }
}

/// Where and how a config is read
#[derive(Clone, Debug, Default)]
pub struct Read {
    /// counts more than the file: `{"tries": 5}`
    pub over: Map<String, Value>,
    /// another place where the same website is, such as a preview
    pub from: Option<Source>,
    /// a public website is fine as well
    pub live: bool,
}

/// Puts in what is not set, and says clearly what is wrong. `dir`: the folder that paths are seen from.
/// `file`: what to call it in an error, "unsnag.json" if empty.
pub fn complete(c: &Value, dir: &Path, live: bool, file: &str) -> Result<Config> {
    let file = if file.is_empty() { "unsnag.json" } else { file };
    let wrong = |why: String| Error::new(format!("{file}: {why}"));
    sound(c).map_err(wrong)?;
    let (site, front) = address(c, live, wrong)?;
    let tasks = tasks(c, &front).map_err(wrong)?;
    let set = |name: &str| json::truthy(c.get(name));
    let word = |name: &str| if set(name) { json::said(c.get(name)) } else { String::new() };
    let at = |name: &str, usual: &str| path::resolve(dir, if set(name) { word(name) } else { usual.into() });
    let count = |name: &str, usual: usize| c[name].as_f64().map_or(usual, |n| n as usize);
    let texts = |name: &str| match &c[name] {
        Value::Array(all) => all.iter().map(|x| json::said(Some(x))).collect(),
        x => Some(json::said(Some(x))).filter(|x| !x.is_empty()).into_iter().collect::<Vec<_>>(),
    };
    // Visitors who share one site that is put back in between have to come one after the other.
    let shared = set("reset") || (set("keep") && set("serve") && !set("site"));
    Ok(Config {
        site,
        front,
        live,
        serve: word("serve"),
        folder: if set("folder") { at("folder", "").to_string_lossy().into_owned() } else { String::new() },
        keep: set("keep"),
        reset: word("reset"),
        enter: word("enter"),
        cwd: at("cwd", "."),
        hosts: texts("hosts"),
        tasks,
        tries: count("tries", 3),
        rounds: count("rounds", 3),
        steps: count("steps", 20),
        parallel: count("parallel", if shared { 1 } else { 6 }),
        max_cost: c["maxCost"].as_f64().unwrap_or(0.0),
        model: word("model"),
        also: texts("also"),
        fixer: word("fixer"),
        judge: word("judge"),
        browser: word("browser").parse().ok(),
        patch: at("patch", "unsnag.patch.json"),
        out: at("out", ".unsnag"),
    })
}

/// The first name that is not known. One without letters says nothing, so it is passed over.
fn odd(x: &Value, known: &[&str]) -> Option<String> {
    json::entries(x).into_iter().map(|(name, _)| name).find(|name| !known.contains(&name.as_str())).filter(|name| !name.is_empty())
}

/// Is everything of the right kind? If not, the error says what is wrong.
fn sound(c: &Value) -> Result<(), String> {
    if !c.is_object() && !c.is_array() {
        return Err("it has to be a JSON object".into());
    }
    if let Some(odd) = odd(c, &KEYS) {
        return Err(format!(r#""{odd}" is not known. Possible are {}"#, KEYS[..KEYS.len() - 1].join(", ")));
    }
    // The numbers, and how small they may be
    for (name, least) in [("tries", 1), ("rounds", 0), ("steps", 1), ("parallel", 1), ("maxCost", 0)] {
        let fine = |n: f64| n >= f64::from(least) && (name == "maxCost" || n.fract() == 0.0);
        if let Some(x) = c.get(name).filter(|x| !x.as_f64().is_some_and(fine)) {
            return Err(format!(r#""{name}" has to be a number from {least} on, not {}"#, json::text(x)));
        }
    }
    for name in ["site", "serve", "folder", "cwd", "patch", "out"] {
        if let Some(x) = c.get(name).filter(|x| !x.is_string()) {
            return Err(format!(r#""{name}" has to be a text, not {}"#, json::text(x)));
        }
    }
    if c.get("tasks").is_some_and(|x| !x.is_array()) {
        return Err(r#""tasks" has to be a list"#.into());
    }
    if let Some(x) = c.get("hosts").filter(|x| !x.as_array().is_some_and(|all| all.iter().all(is_host))) {
        return Err(format!(r#""hosts" has to be a list of websites, such as ["pay.example.com"], not {}"#, json::text(x)));
    }
    if let Some(x) = c.get("browser").filter(|x| json::truthy(Some(x)) && !matches!(json::said(Some(x)).as_str(), "lightpanda" | "chrome"))
    {
        return Err(format!(r#""browser" can be lightpanda or chrome, not "{}""#, json::said(Some(x))));
    }
    if ["site", "serve", "folder"].iter().all(|name| !json::truthy(c.get(name))) {
        let ways = r#""site" (an address), "serve" (a command that starts the site) or "folder" (with the files of a static site)"#;
        return Err(format!("it needs {ways}"));
    }
    Ok(())
}

fn is_host(x: &Value) -> bool {
    let whole = |h: &str| if h.starts_with("http://") || h.starts_with("https://") { h.to_string() } else { format!("https://{h}") };
    x.as_str().is_some_and(|h| Url::parse(&whole(h)).is_ok())
}

/// The address of the site without the slash at its end, and the path it begins at
fn address(c: &Value, live: bool, wrong: impl Fn(String) -> Error) -> Result<(String, String)> {
    let whole = c["site"].as_str().unwrap_or_default();
    let site = whole.trim_end_matches('/');
    if site.is_empty() {
        return Ok((String::new(), "/".into()));
    }
    let url = Url::parse(whole).map_err(|_| wrong(format!(r#""{site}" is not an address"#)))?;
    let host = url.host_str().unwrap_or_default();
    if !live && !guard::is_private(host) {
        return Err(Error::new(format!(
            "{host} is a public website. Unsnag clicks on everything it does not understand, so use a copy on your own computer. If it is your site and you know that nothing can break, add --live. Buttons that pay, delete or send are left alone then."
        )));
    }
    Ok((site.into(), after_host(&url)))
}

/// Path, query and place on the page, such as "/shop?x=1#top"
pub fn after_host(url: &Url) -> String {
    let part = |sign: char, x: Option<&str>| x.filter(|x| !x.is_empty()).map(|x| format!("{sign}{x}")).unwrap_or_default();
    format!("{}{}{}", url.path(), part('?', url.query()), part('#', url.fragment()))
}

fn tasks(c: &Value, front: &str) -> Result<Vec<Task>, String> {
    let all = c["tasks"].as_array().map(Vec::as_slice).unwrap_or_default();
    let tasks = all.iter().enumerate().map(|(i, t)| task(&format!("task {}", i + 1), t, front)).collect::<Result<Vec<Task>, _>>()?;
    let twice = tasks.iter().enumerate().find(|(i, t)| tasks[..*i].iter().any(|x| x.name == t.name));
    twice.map_or(Ok(()), |(_, t)| Err(format!(r#"two tasks are called "{}""#, t.name)))?;
    Ok(tasks)
}

fn task(at: &str, t: &Value, front: &str) -> Result<Task, String> {
    if !json::truthy(t.get("goal")) {
        return Err(format!(r#"{at} has no "goal""#));
    }
    if let Some(odd) = odd(t, &TASK) {
        return Err(format!(r#"{at}: "{odd}" is not known. Possible are {}"#, TASK.join(", ")));
    }
    if !json::truthy(t.get("done")) {
        return Err(format!(r#"{at} has no "done". Say how to tell that it worked, for example {{ "text": "Thank you" }} or a sentence"#));
    }
    if !t["done"].is_string()
        && let Some(odd) = odd(&t["done"], &DONE)
    {
        return Err(format!(r#"{at}: "{odd}" is not known in "done". Possible are {}"#, DONE.join(", ")));
    }
    let name = match (json::truthy(t.get("name")), t["goal"].as_str()) {
        (true, _) => t["name"].clone(),
        (_, Some(goal)) if js::len(goal) > 60 => json!(format!("{}…", js::slice(goal, 0, 59))),
        _ => t["goal"].clone(),
    };
    let mut whole = Map::from_iter([("start".to_string(), json!(front))]);
    whole.extend(json::entries(t));
    whole.insert("name".into(), name);
    Ok(Task::from(Value::Object(whole)))
}

/// Reads unsnag.json. `file` is what it is called in an error as well.
pub async fn load_config(file: &str, o: Read) -> Result<Config> {
    let text = tokio::fs::read(file).await;
    let text = text.map_err(|_| Error::new(format!("There is no {file} here. Make one with: unsnag init <site>")))?;
    let c = json::parse(&String::from_utf8_lossy(&text)).map_err(|e| Error::new(format!("{file} is not valid JSON: {e}")))?;
    let mut all = Map::from_iter(json::entries(&c));
    if let Some(from) = o.from {
        all.retain(|name, _| !["site", "serve", "folder", "keep"].contains(&name.as_str()));
        all.extend(json::entries(&json!(from)));
    }
    all.extend(o.over);
    let dir = path::resolve("", file).parent().map(Path::to_path_buf).unwrap_or_default();
    complete(&Value::Object(all), &dir, o.live, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buy() -> Value {
        json!({ "goal": "Buy it", "done": { "text": "Thank you" } })
    }

    fn with(more: Value) -> Result<Config> {
        let mut c = Map::from_iter(json::entries(&json!({ "serve": "npm start", "tasks": [buy()] })));
        c.extend(json::entries(&more));
        complete(&Value::Object(c), Path::new("/shop"), false, "")
    }

    fn wrong(more: Value, why: &str) {
        let said = with(more.clone()).expect_err(&more.to_string()).to_string();
        assert!(said.contains(why), "{more}: {said}");
    }

    #[test]
    fn what_is_missing_is_filled_in_and_what_is_wrong_is_said() {
        let c = with(json!({ "tasks": [buy(), { "goal": "x".repeat(80), "done": "It worked" }] })).unwrap();
        assert_eq!((c.tries, c.patch.to_str().unwrap()), (3, "/shop/unsnag.patch.json"));
        assert_eq!(c.tasks.iter().map(|t| (t.start.as_str(), js::len(&t.name))).collect::<Vec<_>>(), [("/", 6), ("/", 60)]);
        assert_eq!(with(json!({ "serve": "", "site": "http://localhost:3000/", "reset": "/reset" })).unwrap().parallel, 1);

        wrong(json!({ "serve": "" }), r#"needs "site""#);
        wrong(json!({ "colour": 1 }), r#""colour" is not known"#);
        wrong(json!({ "tasks": [{ "done": "x" }] }), r#"task 1 has no "goal""#);
        wrong(json!({ "tasks": [{ "goal": "x" }] }), "how to tell that it worked");
        wrong(json!({ "tasks": [{ "goal": "x", "done": { "texts": "y" } }] }), r#""texts" is not known in "done""#);
        wrong(json!({ "tasks": [buy(), buy()] }), r#"two tasks are called "Buy it""#);
        wrong(json!({ "site": "https://example.com" }), "public website. Unsnag clicks on everything");
        wrong(json!({ "hosts": "pay.example.com" }), r#""hosts" has to be a list of websites"#);
        wrong(json!({ "hosts": ["not a host"] }), r#""hosts" has to be a list of websites"#);
        assert!(complete(&json!({ "site": "https://example.com", "tasks": [] }), Path::new("."), true, "").unwrap().live);
    }

    #[test]
    fn numbers_and_lists_are_what_they_should_be() {
        wrong(json!({ "tries": 0 }), r#"unsnag.json: "tries" has to be a number from 1 on, not 0"#);
        wrong(json!({ "steps": "20" }), r#""steps" has to be a number from 1 on, not "20""#);
        wrong(json!({ "parallel": 1.5 }), r#""parallel""#);
        wrong(json!({ "maxCost": null }), "from 0 on, not null");
        wrong(json!({ "tasks": {} }), "has to be a list");
        wrong(json!({ "site": 5 }), r#""site" has to be a text, not 5"#);
        wrong(json!({ "browser": "firefox" }), r#"lightpanda or chrome, not "firefox""#);
        // A typing mistake here would quietly show the task to the fixer.
        wrong(json!({ "tasks": [{ "goal": "x", "done": "y", "holdout": true }] }), r#"task 1: "holdout" is not known"#);
        let c = with(json!({ "tries": 2.0, "maxCost": 0.5, "browser": "chrome", "also": ["a", "b"] })).unwrap();
        assert_eq!((c.tries, c.max_cost, c.browser, c.also.len()), (2, 0.5, Some(Engine::Chrome), 2));
    }

    #[test]
    fn the_schema_for_editors_knows_the_same_words() {
        let schema: Value = serde_json::from_str(include_str!("../schema.json")).unwrap();
        let sorted = |mut words: Vec<String>| {
            words.sort();
            words
        };
        let names = |at: &str| sorted(schema.pointer(at).unwrap().as_object().unwrap().keys().cloned().collect());
        let known = |words: &[&str]| sorted(words.iter().map(|w| w.to_string()).collect());
        assert_eq!(names("/properties"), known(&KEYS));
        assert_eq!(names("/definitions/task/properties"), known(&TASK));
        assert_eq!(names("/definitions/done/properties"), known(&DONE));
        assert_eq!(schema["additionalProperties"], false);

        let demo: Value = serde_json::from_str(include_str!("../demo/unsnag.json")).unwrap();
        assert!(demo.as_object().unwrap().keys().all(|k| KEYS.contains(&k.as_str())));
        assert_eq!(complete(&demo, Path::new("."), false, "").unwrap().tasks.len(), 15);

        // What it says about numbers that are not set is true.
        let c = with(json!({})).unwrap();
        for (name, n) in [("tries", c.tries), ("rounds", c.rounds), ("steps", c.steps), ("parallel", c.parallel)] {
            assert_eq!(schema["properties"][name]["default"], n, "{name}");
        }
    }

    #[test]
    fn a_task_is_written_down_as_it_was() {
        let c = with(json!({ "tasks": [{ "hold": true, "goal": "x", "done": { "text": ["a", 5], "answer": "" } }] })).unwrap();
        assert_eq!(json::text(&c.tasks), r#"[{"start":"/","hold":true,"goal":"x","done":{"text":["a",5],"answer":""},"name":"x"}]"#);
        let done = &c.tasks[0].done;
        assert_eq!((done.text.join(" "), done.answer.as_deref(), done.exact, c.tasks[0].hold), ("a 5".into(), Some(""), false, true));
        assert!(Task::from(buy()).done.exact);
        assert_eq!(
            Task::from(json!({ "goal": "x", "done": "It worked" })).done,
            Done { see: Some("It worked".into()), ..Default::default() }
        );
    }

    #[tokio::test]
    async fn the_same_tasks_on_another_site() {
        let dir = std::env::temp_dir().join(format!("unsnag-config-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let at = |name: &str| dir.join(name).to_string_lossy().into_owned();
        let load = |name: &str, o: Read| {
            let file = at(name);
            async move { load_config(&file, o).await }
        };
        assert!(load("unsnag.json", Read::default()).await.unwrap_err().to_string().contains("unsnag init"));
        std::fs::write(at("unsnag.json"), r#"{ "serve": "#).unwrap();
        assert!(load("unsnag.json", Read::default()).await.unwrap_err().to_string().contains("not valid JSON"));
        std::fs::write(at("other.json"), r#"{ "colour": 1 }"#).unwrap();
        assert!(load("other.json", Read::default()).await.unwrap_err().to_string().contains(r#"other.json: "colour" is not known"#));

        let task = json!({ "goal": "Buy it", "done": "It is bought" });
        std::fs::write(at("unsnag.json"), json!({ "serve": "npm start", "keep": true, "cwd": "web", "tasks": [task] }).to_string())
            .unwrap();
        let own = load("unsnag.json", Read { over: Map::from_iter([("tries".into(), json!(5))]), ..Default::default() }).await.unwrap();
        assert_eq!(
            (own.serve.as_str(), own.cwd, own.parallel, own.patch, own.tries),
            ("npm start", dir.join("web"), 1, dir.join("unsnag.patch.json"), 5)
        );
        let from = |site: &str| Some(Source { site: site.into(), ..Default::default() });
        let other =
            load("unsnag.json", Read { from: from("https://preview.example/shop/"), live: true, ..Default::default() }).await.unwrap();
        assert_eq!((other.serve.as_str(), other.keep, other.site.as_str(), other.parallel), ("", false, "https://preview.example/shop", 6));
        assert_eq!((other.front.as_str(), other.tasks[0].start.as_str()), ("/shop/", "/shop/"));
        let public = load("unsnag.json", Read { from: from("https://preview.example"), ..Default::default() }).await.unwrap_err();
        assert!(public.to_string().contains("public website"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn who_has_chosen_an_ai_gets_that_one() {
        let m = minds("ollama:a", "ollama:b", "ollama:c");
        assert_eq!([m.model, m.fixer, m.judge], ["ollama:a", "ollama:b", "ollama:c"]);
    }
}
