//! An AI writes the tasks, and every one of them is tried out before it counts. The AIs follow a script.

mod shop;
mod site;

use pacenote::ai::Question;
use pacenote::js;
use serde_json::{Value, json};
use site::{Scripted, named, page};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use unsnag::config::{Config, complete};
use unsnag::improve::{Event, Make, On};
use unsnag::init::{Options, draft, written};

/// As the AI has to write it: every part is there, most of them are empty.
fn task(name: &str, goal: &str, start: &str, done: Value) -> Value {
    let mut all = json!({ "at": "", "text": [], "not": [], "url": "", "answer": "", "js": "" });
    all.as_object_mut().unwrap().extend(done.as_object().unwrap().clone());
    json!({ "name": name, "goal": goal, "start": start, "done": all })
}

/// Part of a task, the name to press for it, and what to answer then
type Way = (&'static str, &'static str, &'static str);

/// What a visitor does who goes by the names that Pacenote gives.
fn solve(ways: &[Way], text: &str) -> Value {
    let goal = &js::re("^TASK: (.*)", "m").captures(text).expect("a task")[1];
    let Some((_, press, answer)) = ways.iter().find(|(part, ..)| goal.contains(part)) else { return json!("fail I do not know how") };
    if js::re(r"^1\. ", "m").is_match(text) {
        return json!(format!("done {}", if answer.is_empty() { "It is done." } else { answer }));
    }
    let now = &text[text.rfind("\nPAGE:").expect("a page")..];
    json!(format!("click {}", &js::re(&format!(r"\[(\d+)\][^\[\n]*{press}"), "").captures(now).expect("something to press")[1]))
}

fn plans(q: &Question) -> bool {
    q.system.starts_with("You plan")
}

/// The strong AI plans, and also helps when the quick one gives up. `lists`: its tasks, the first time and the second time
fn planner(lists: Vec<Vec<Value>>, ways: &'static [Way]) -> Arc<Scripted> {
    let asked = AtomicUsize::new(0);
    named("fixer", move |q| {
        if !plans(q) {
            return solve(ways, &q.text);
        }
        json!({ "tasks": lists.get(asked.fetch_add(1, Ordering::Relaxed)).cloned().unwrap_or_default() })
    })
}

/// What the planner was asked
fn asked(ai: &Scripted) -> Vec<String> {
    ai.seen().into_iter().filter(plans).map(|q| q.text).collect()
}

/// With these AIs, and a list of everything that is told
async fn options(strong: &Arc<Scripted>, ways: &'static [Way]) -> (Options, Arc<Mutex<Vec<Event>>>) {
    let strong = strong.clone();
    let make: Make = Arc::new(move |name, _| if name == "fixer" { strong.clone() } else { named(name, |q| solve(ways, &q.text)) });
    let events: Arc<Mutex<Vec<Event>>> = Arc::default();
    let kept = events.clone();
    let on: On = Arc::new(move |e| kept.lock().unwrap().push(e));
    (Options { on: Some(on), make: Some(make), browser: Some(site::browser().await), ..Options::default() }, events)
}

fn config(settings: Value, live: bool) -> Config {
    complete(&settings, Path::new("."), live, "").unwrap()
}

#[track_caller]
fn matches(pattern: &str, text: &str) {
    assert!(js::re(pattern, "").is_match(text), "{pattern} is not in {text}");
}

#[test]
fn only_what_was_really_done_once_becomes_a_task() {
    const WAYS: &[Way] = &[
        ("wrapped", "gift switch", ""),
        ("newsletter", "news switch", ""),
        ("wash", "Care", "At 40 degrees, inside out."),
        ("shirt buttons", r"\(save\?", ""),
        ("German", "Deutsch", ""),
    ];
    const NEWS: &str = "!document.querySelector(\"[data-k=news]\").classList.contains(\"on\")";
    const DARK: &str = "document.querySelector(\"[data-k=dark]\").classList.contains(\"on\")";
    const GERMAN: &str = "[...document.querySelectorAll(\".chip.on\")].some((c) => c.textContent === \"Deutsch\")";
    site::run(async {
        let strong = planner(
            vec![
                vec![
                    task("gift", "Have my things wrapped as a gift.", "/bag", json!({ "text": ["Gift wrap"] })),
                    task("gift", "The same name once more.", "/bag", json!({ "text": ["Gift wrap"] })),
                    task("news", "Stop the newsletter.", "/settings", json!({ "js": NEWS })),
                    task("care", "How do I wash the iron-on patch?", "/item/6", json!({ "answer": "40" })),
                    task("language", "Show me everything in German.", "/settings", json!({ "text": ["Settings"] })),
                    task(
                        "save",
                        "Save the shirt buttons for later.",
                        "/item/2",
                        json!({ "at": "/saved", "text": ["A pack of shirt buttons"] }),
                    ),
                    task("dark", "Make the mat darker, it hurts my eyes.", "/settings", json!({ "at": "/settings", "js": DARK })),
                    task("blog", "Read the blog.", "/blog", json!({ "url": "/blog/1" })),
                    task("dream", "Dream about wool.", "/", json!({})),
                ],
                vec![
                    task("language", "Show me everything in German.", "/settings", json!({ "js": GERMAN })),
                    task(
                        "save",
                        "Save the shirt buttons for later.",
                        "/item/2",
                        json!({ "at": "/saved", "text": ["Shirt buttons", "Silk thread"] }),
                    ),
                    task("news", "Something that is there already.", "/", json!({ "text": ["x"] })),
                ],
            ],
            &[("darker", "dark switch", "")],
        );
        let (o, events) = options(&strong, WAYS).await;
        let tape = json!({ "name": "tape", "goal": "I need four rolls of hem tape.", "done": { "js": "false" } });
        let shop = config(json!({ "serve": shop::SERVE, "model": "visitor", "fixer": "fixer", "parallel": 8, "tasks": [tape] }), false);
        let r = draft(&shop, Options { count: 9, ..o }).await.unwrap();

        // With six or more, every third one is kept back from the fixer.
        let want = json!([
            { "name": "gift", "start": "/bag", "goal": "Have my things wrapped as a gift.", "done": { "text": "Gift wrap" } },
            { "name": "news", "start": "/settings", "goal": "Stop the newsletter.", "done": { "js": NEWS } },
            { "name": "care", "hold": true, "start": "/item/6", "goal": "How do I wash the iron-on patch?", "done": { "answer": "40" } },
            { "name": "dark", "start": "/settings", "goal": "Make the mat darker, it hurts my eyes.", "done": { "at": "/settings", "js": DARK } },
            { "name": "language", "start": "/settings", "goal": "Show me everything in German.", "done": { "js": GERMAN } },
            { "name": "save", "hold": true, "start": "/item/2", "goal": "Save the shirt buttons for later.", "done": { "at": "/saved", "text": ["Shirt buttons", "Silk thread"] } }
        ]);
        assert_eq!(json!(r.tasks), want, "{:?}", r.dropped);
        let dropped: Vec<_> = r.dropped.iter().map(|d| [d.task.name.as_str(), &d.why]).collect();
        assert_eq!(dropped, [["blog", "/blog cannot be opened (404)"], ["dream", "there is no check"]]);
        assert!(["/bag", "/settings", "/item/1"].iter().all(|p| r.pages.iter().any(|x| x == p)), "{:?}", r.pages);
        assert!(r.spent.calls > 12 && r.spent.cost > 0.01, "{:?}", r.spent);

        // What the planner was told: the pages, how the site writes down what is on, and what went wrong with what really happened.
        let asked = asked(&strong);
        let [first, second] = &asked[..] else { panic!("it was asked {} times", asked.len()) };
        matches(r#"======== /bag {3}"Your bag \| Loose Ends""#, first);
        assert!(first.contains(r#"<div class="sw on" data-do="set" data-k="news"></div>"#));
        matches(
            r"Every task begins with a fresh copy[^]*THESE TASKS EXIST ALREADY\. Write other ones:\n- I need four rolls of hem tape\.\n\nWrite 9 tasks\.",
            first,
        );
        matches(r#"TASK \{"name":"language"[^\n]*\nWRONG: the check is passed by a page that nobody has touched"#, second);
        matches(
            r#"TASK \{"name":"save"[^\n]*\nWRONG: "A pack of shirt buttons" cannot be read on /saved\nWHAT AN AGENT DID:\n- clicked [^\n]*save[^\n]*\n[^]*IT ENDED ON /item/2\. AFTER THAT ONE CAN READ ON /saved:\n"""[^]*Silk thread[^]*""""#,
            second,
        );
        assert!(!second.contains("\"name\":\"gift\""));
        let events = events.lock().unwrap();
        let steps: Vec<_> = events.iter().filter(|e| !matches!(e, Event::Tried { .. } | Event::Note(_))).collect();
        assert!(
            matches!(steps[..], [Event::Looked { .. }, Event::Drafted { again: false, .. }, Event::Drafted { again: true, .. }]),
            "{steps:?}"
        );
        let mut worked: Vec<_> =
            events.iter().filter_map(|e| if let Event::Tried { task, ok: true, .. } = e { Some(task.as_str()) } else { None }).collect();
        worked.sort_unstable();
        assert_eq!(worked, ["care", "dark", "gift", "language", "news", "save"]);
    });
}

#[test]
fn a_site_that_remembers_what_visitors_do_only_gets_tasks_that_leave_nothing_behind() {
    const WAYS: &[Way] = &[("like", "Like", ""), ("open", "Opening hours", "From 9 to 17")];
    site::run(async {
        let likes = Arc::new(AtomicUsize::new(0));
        let (read, more) = (likes.clone(), likes.clone());
        let home = move |_: &site::Asked| {
            let likes = read.load(Ordering::Relaxed);
            page(&format!("<h1>Boats</h1><p>{likes} people like it</p><button onclick=\"fetch('/like',{{method:'POST'}}).then(()=>location.reload())\">Like</button><button onclick=\"document.querySelector('#more').hidden=false\">Opening hours</button><p id=\"more\" hidden>From 9 to 17</p>")).into()
        };
        let like = move |_: &site::Asked| {
            more.fetch_add(1, Ordering::Relaxed);
            "".into()
        };
        let s = site::site().on("/", home).on("POST /like", like).start().await;
        let hours = |answer: &str| task("hours", "When is it open?", "/", json!({ "answer": answer }));
        let strong =
            planner(vec![vec![task("like", "Say that I like it.", "/", json!({ "not": ["0 people"] })), hours(r"/9\D+17/")]], WAYS);
        let (o, events) = options(&strong, WAYS).await;
        let one = config(json!({ "site": s.url, "model": "visitor", "fixer": "fixer", "parallel": 1, "tasks": [] }), false);
        let r = draft(&one, o).await.unwrap();
        assert_eq!(
            json!(r.tasks),
            json!([{ "name": "hours", "goal": "When is it open?", "done": { "answer": r"/9\D+17/" } }]),
            "{:?}",
            r.dropped
        );
        assert!(r.dropped[0].why.contains("it worked, but the website keeps it"), "{}", r.dropped[0].why);
        let noted = events.lock().unwrap().iter().any(|e| matches!(e, Event::Note(n) if n.contains("The site keeps what visitors do")));
        assert!(noted, "{events:?}");
        assert!(asked(&strong)[0].contains("All agents use the same copy of the website, one after the other"));
        assert_eq!(likes.load(Ordering::Relaxed), 1);

        // Somebody else's website: nothing that is hard to undo is pressed, and the planner knows it.
        let live = planner(vec![vec![hours("17")]], WAYS);
        let public = config(json!({ "site": s.url, "model": "visitor", "fixer": "fixer", "tasks": [] }), true);
        draft(&public, options(&live, WAYS).await.0).await.unwrap();
        assert!(asked(&live)[0].contains("This website is in real use. Only take tasks that change nothing"));
    });
}

#[test]
fn the_file_is_written_the_way_a_person_would_write_it() {
    let tasks = [
        json!({ "name": "gift", "start": "/bag", "goal": "Wrap \"it\" up.", "done": { "text": ["a", "b"] } }),
        json!({ "name": "x", "hold": true, "goal": "Y?", "done": { "answer": "/\\d+/" } }),
    ];
    let settings = json!({ "$schema": "./schema.json", "serve": "npm start" });
    let text = written(settings.as_object().unwrap(), &tasks);
    let want = r#"{
  "$schema": "./schema.json",
  "serve": "npm start",
  "tasks": [
    { "name": "gift", "start": "/bag", "goal": "Wrap \"it\" up.", "done": { "text": ["a", "b"] } },
    { "name": "x", "hold": true, "goal": "Y?", "done": { "answer": "/\\d+/" } }
  ]
}
"#;
    assert_eq!(text, want);
    let back = config(serde_json::from_str(&text).unwrap(), false);
    assert_eq!(
        back.tasks.iter().map(|t| (t.name.as_str(), t.hold, t.goal.as_str())).collect::<Vec<_>>(),
        [("gift", false, "Wrap \"it\" up."), ("x", true, "Y?")]
    );
}
