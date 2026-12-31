//! What people get to see at the end: the page, the list for coding agents, the files.

mod folder;
mod site;

use folder::Folder;
use pacenote::js;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;
use unsnag::config::Config;
use unsnag::improve::{Check, Outcome};
use unsnag::patch::checked;
use unsnag::report::{Links, MOST, briefly, html, markdown, odds, patch_of, replays, save, state, state_of_check};
use unsnag::stats::compare;
use unsnag::visit::Visit;

/// Websites write whatever they like, also this.
const BAD: &str = r#"<img src=x onerror="window.bad=1">"#;
const SCRIPT: &str = "</script><script>window.bad=1</script>";

#[track_caller]
fn has(text: &str, pattern: &str) {
    assert!(js::re(pattern, "").is_match(text), "{pattern} is not in this:\n{text}");
}

/// One try. `stuck`: how often it pressed something and saw nothing happen.
fn tried(task: &str, ok: bool, steps: usize, stuck: usize) -> Visit {
    let list = |n: usize, one: &dyn Fn(usize) -> Value| (0..n).map(one).collect::<Value>();
    let did = json!([{ "say": "clicked it", "ok": true, "idle": false }]);
    let turns = list(
        steps,
        &|i| json!({ "url": format!("http://x/item/{i}"), "title": "Item", "state": format!("s{i}"), "acts": i.min(stuck), "did": did }),
    );
    let print = json!({ "css": ".heart", "name": "", "hints": format!("heart {BAD}") });
    let acts = list(stuck, &|_| json!({ "cmd": { "verb": "click", "i": 1 }, "ok": true, "idle": true, "print": print }));
    let seen = list(
        steps,
        &|i| json!({ "url": format!("http://x/item/{i}"), "title": "Item", "notes": "[1] Buy", "text": "click 1", "did": did, "ms": 1 }),
    );
    let why = if ok { "" } else { "it gave up" };
    let all = json!({
        "task": task, "ok": ok, "done": ok, "said": if ok { "done" } else { "fail" }, "why": why, "model": "small", "steps": steps, "turns": turns, "acts": acts,
        "used": if ok { json!([0]) } else { json!([]) }, "spent": { "calls": steps, "in": 100, "out": 10, "cost": 0.001 }, "ms": 9,
        "trace": { "goal": task, "ms": 9, "steps": seen, "result": { "ok": ok, "answer": "" } },
    });
    serde_json::from_value(all).expect("a visit")
}

fn fixes() -> Value {
    json!([
        { "page": "/item/*", "find": ".heart", "set": { "role": "button", "aria-label": "Save {text:h3}", "aria-pressed": "{is:.on}" }, "why": format!("A heart without a name {BAD}") },
        { "find": "nav > a", "set": { "aria-label": "Bag" }, "why": "" },
    ])
}

fn result(fixes: Value) -> Outcome {
    let (a, b, c) = (format!("Save | {BAD}"), "gift", "kept");
    let tasks = json!([
        { "name": a, "goal": format!("Save the \"tea\" {SCRIPT}"), "done": { "text": "x" } },
        { "name": b, "goal": "gift", "done": { "text": "x" } },
        { "name": c, "goal": "Find `out`", "hold": true, "done": { "answer": "3" } },
    ]);
    let before = vec![
        Visit { why: format!("no \"Save\" {BAD}"), ..tried(&a, false, 9, 3) },
        tried(&a, true, 7, 0),
        Visit { done: true, ..tried(b, false, 8, 0) },
        tried(b, false, 6, 0),
        tried(c, true, 5, 0),
        tried(c, false, 5, 0),
    ];
    let after = match fixes.as_array().is_some_and(|l| l.is_empty()) {
        true => before.clone(),
        false => vec![
            tried(&a, true, 3, 0),
            tried(&a, true, 3, 0),
            tried(b, true, 2, 0),
            tried(b, true, 2, 0),
            tried(c, true, 2, 0),
            Visit { why: "counted wrong".into(), ..tried(c, false, 4, 0) },
        ],
    };
    let kept = |l: &[Visit]| l.iter().filter(|v| v.task == c).cloned().collect::<Vec<_>>();
    let against = |x: &[Visit], y: &[Visit]| compare(&x.iter().collect::<Vec<_>>(), &y.iter().collect::<Vec<_>>());
    let named = [
        json!({ "hits": 4, "used": 5, "examples": [
            { "path": "/item/1", "html": format!("<span class=\"heart\">{BAD}</span>"), "set": { "role": "button", "aria-label": format!("Save tea {BAD}"), "aria-pressed": "false" } },
            { "path": "/item/2", "html": "<span class=\"heart on\"></span>", "set": { "role": "button", "aria-label": "Save cake", "aria-pressed": "true" } },
        ] }),
        json!({ "hits": 4, "used": null, "examples": [{ "path": "/", "html": "<a href=\"/bag\">``<b>3</b></a>", "set": { "aria-label": "Bag" } }] }),
    ];
    let more = json!({
        "date": "2026-12-30T10:00:00.000Z", "site": "", "models": { "visitor": "small", "fixer": format!("big {BAD}"), "judge": "big" }, "tasks": tasks, "fixes": fixes, "left": {},
        "named": named[..fixes.as_array().map_or(0, Vec::len)], "dropped": [{ "fix": { "find": ".x", "set": { "role": "button" } }, "why": "does nothing" }],
        "before": before, "after": after, "all": against(&before, &after), "hold": against(&kept(&before), &kept(&after)), "rounds": [],
        "places": [{ "page": "/item/*", "css": format!(".heart{BAD}"), "name": "", "hint": format!("heart {BAD}"), "count": 3, "visits": 2, "what": { "blind": 2, "again": 1 }, "tasks": [a] }],
        "proofs": [], "safe": { "pages": 1, "pictures": true, "axe": { "before": 7, "after": 2 } },
        "also": [{ "model": format!("other|{BAD}"), "before": before, "after": after, "all": against(&before, &after) }],
        "spent": { "calls": 1234, "in": 1, "out": 1, "cost": 0.056 }, "ms": 100_000,
    });
    serde_json::from_value(more).expect("a result")
}

fn links() -> Links {
    Links { replays: "replays.html".into(), list: "FIXES.md".into(), script: "unsnag.js".into() }
}

#[test]
fn luck_is_said_the_way_people_say_it() {
    has(&odds(0.3), "can still be luck: .* 30 times in 100");
    has(&odds(1.0), "almost always");
    has(&odds(0.049), "about once in 20 times");
    has(&odds(5.4e-6), "about once in 190,000 times");
    has(&odds(1e-12), "practically impossible");
}

const LOOK: &str = "({
  bad: window.bad === undefined, odd: document.querySelectorAll('img, script, iframe, [onerror]').length, h1: document.querySelector('h1').textContent, lead: [...document.querySelectorAll('.lead')].map((e) => e.textContent),
  tries: document.querySelectorAll('.tries .thread').length, loops: [...document.querySelectorAll('.tries .b .thread')].reduce((n, e) => n + (e.getAttribute('d').match(/C/g) || []).length, 0),
  knots: document.querySelectorAll('.tries .knot:not(.hollow)').length, hollow: document.querySelectorAll('.tries .knot.hollow').length, frayed: document.querySelectorAll('.tries .frayed').length,
  heads: [...document.querySelectorAll('h2')].map((e) => e.textContent), links: [...document.querySelectorAll('a')].map((e) => e.getAttribute('href')), text: document.body.textContent, first: document.querySelector('.tries svg').getAttribute('aria-label'),
})";

#[test]
fn the_page_shows_every_try_and_nothing_of_a_website_becomes_html_in_it() {
    let r = result(fixes());
    site::run(async {
        let p = site::open(&html(&r, &links()), json!([])).await;
        let seen = p.eval(LOOK).await.expect("the page");
        assert_eq!((&seen["bad"], &seen["odd"]), (&json!(true), &json!(0)));
        assert_eq!(seen["h1"], "AI agents now finish 5 of 6 tries. Before the fixes it was 2.");
        has(seen["lead"][0].as_str().unwrap(), r"60 % fewer steps \(40 before, 16 now\)\. This can still be luck");
        has(seen["lead"][1].as_str().unwrap(), r"On the 1 task that .* never heard of, it went from 1 to 1 of 2\.");
        assert_eq!(["tries", "loops", "knots", "hollow", "frayed"].map(|k| seen[k].as_u64().unwrap()), [12, 3, 7, 1, 4]);
        has(seen["first"].as_str().unwrap(), "^Try 1: not done, 9 steps, stuck 3 times\\. no \"Save\" .*Try 2: done, 7 steps$");
        let heads =
            ["Tasks the fixer never heard of", "Where visitors got stuck before", "2 fixes", "Did anything else change?", "What to do now"];
        assert_eq!(seen["heads"], json!(heads));
        assert_eq!(seen["links"], json!(["replays.html", "FIXES.md"]));
        let text = seen["text"].as_str().unwrap();
        let examples = format!("“Save tea {BAD}”, “Save cake”");
        for t in [
            BAD,
            SCRIPT,
            "1,234 AI calls, $0.056, 2 minutes",
            "7 before, 2 with the fixes",
            "1 page was compared",
            "the same picture in Chrome",
            "1 idea was thrown away",
            &examples,
            "5 tries",
        ] {
            assert!(text.contains(t), "{t} is not in\n{text}");
        }
        p.close().await;
    });

    let none = html(&result(json!([])), &Links::default());
    has(&none, r"<h1>AI agents finished 2 of 6 tries\. There was nothing to fix\.</h1>");
    assert!(!none.contains("What to do now"));
    assert!(!js::re("undefined|NaN|None", "").is_match(&format!("{none}{}", html(&r, &Links::default()))));
}

#[test]
fn the_list_for_coding_agents_says_what_is_there_and_what_is_missing() {
    let m = markdown(&result(fixes()));
    has(&m, "## On `/item/\\*`\n\n- \\[ \\] A heart without a name .*\n {2}- Element: `\\.heart`\n");
    has(&m, r#"- Give it: `role="button"` `aria-label="Save \{text:h3\}"` `aria-pressed="\{is:\.on\}"`"#);
    has(&m, r#"- For example: `role="button" aria-label="Save tea .*` or `role="button" aria-label="Save cake" aria-pressed="true"`"#);
    // Text with ` in it needs more of them around it.
    assert!(m.contains("- Now: ``` <a href=\"/bag\">``<b>3</b></a> ```"), "{m}");
    has(&m, "## On every page\n\n- \\[ \\] This says too little\\.");
}

#[test]
fn the_numbers_for_scripts_and_for_the_page_of_a_run_on_github() {
    let r = result(fixes());
    let b = briefly(&r);
    let side = |ok: usize, tries: usize, steps: usize| json!({ "ok": ok, "tries": tries, "steps": steps });
    assert_eq!((&b["fixes"], &b["before"], &b["after"]), (&json!(2), &side(2, 6, 40), &side(5, 6, 16)));
    assert_eq!(
        (&b["hold"]["after"], &b["also"][0]["after"]["ok"], &b["axe"]),
        (&side(1, 2, 6), &json!(5), &json!({ "before": 7, "after": 2 }))
    );
    let s = state(&r);
    has(&s, "^### Unsnag: 2 → 5 of 6 tries work\n");
    has(&s, r"\| Tasks the fixer never saw \| 1 of 2 \| 1 of 2 \| 10 → 6 \|");
    assert!(!s.contains("<img") && s.contains("other\\|&lt;img"), "{s}");
    has(&state(&result(json!([]))), "2 of 6 tries worked, no fixes");
}

#[test]
fn a_check_on_the_page_of_a_run_on_github() {
    let one = |task: &str, tries: &[bool], steps: usize, why: &str, was: &str, lost: bool| {
        let ok = tries.last() == Some(&true);
        json!({ "task": task, "hold": false, "tries": tries, "ok": ok, "steps": steps, "why": why, "was": was, "lost": lost })
    };
    let tasks = [
        one("a", &[false, true], 4, "", "3/3", false),
        one(&format!("b|{BAD}"), &[false], 9, &format!("no\n| button {BAD}"), "3/3", true),
        one("c", &[false], 9, "x", "0/3", false),
    ];
    let spent = json!({ "calls": 1, "in": 1, "out": 1, "cost": 0 });
    let stale = json!([{ "fix": fixes()[0], "page": "/item/1" }]);
    let r: Check =
        serde_json::from_value(json!({ "tasks": tasks, "stale": stale, "rate": 0.3, "visits": [], "spent": spent, "model": "small" }))
            .expect("a check");
    let c = state_of_check(&r);
    has(&c, "^### Unsnag: 1 of 3 tasks work");
    has(&c, r"\| ✅ \| a \| 4 \| at try 2 \|\n\| ❌ \| b\\\|&lt;img .*\(3/3 when the fixes were made\) \|\n\| ➖ \| c \|");
    has(&c, r"1 fix finds nothing any more, and something new has no name there: \.heart on /item/1");
    assert_eq!(c.lines().filter(|l| l.starts_with("| ")).count(), 4);
}

#[test]
fn of_every_task_one_hard_try_before_and_a_good_one_after_are_kept_for_watching() {
    let r = result(fixes());
    let picked: Vec<_> = replays(&r, MOST).iter().map(|t| (t.label.replace(&format!(" | {BAD}"), ""), t.steps.len())).collect();
    let picked: Vec<_> = picked.iter().map(|(label, steps)| (label.as_str(), *steps)).collect();
    let wanted = [
        ("Save, before", 9),
        ("Save, with the fixes", 3),
        ("gift, before", 8),
        ("gift, with the fixes", 2),
        ("kept, before", 5),
        ("kept, with the fixes", 2),
    ];
    assert_eq!(picked, wanted);
    assert!(replays(&r, 3000).len() < 6);
    assert_eq!(replays(&result(json!([])), MOST).len(), 3);
}

/// The names of all files in it
fn names(dir: impl AsRef<Path>) -> Vec<String> {
    let mut all: Vec<_> =
        fs::read_dir(dir).expect("a folder").map(|f| f.expect("a file").file_name().to_string_lossy().into_owned()).collect();
    all.sort();
    all
}

#[tokio::test]
async fn all_files_are_written_and_the_results_stay_out_of_the_repository() {
    let dir = Folder::new("report");
    let all = [".gitignore", "FIXES.md", "replays.html", "report.html", "result.json"];
    let config = Config { patch: dir.0.join("my.patch.json"), out: dir.0.join("deep/.unsnag"), ..Config::default() };
    let files = save(&result(fixes()), &config).await.expect("files");
    let read = |file: &Path| fs::read_to_string(file).expect("a text");
    let json = |file: &Path| serde_json::from_str::<Value>(&read(file)).expect("JSON");
    assert_eq!(names(&config.out), all);
    assert_eq!(names(&dir.0), ["deep", "my.patch.json", "unsnag.js"]);
    assert_eq!(read(&config.out.join(".gitignore")), "*\n");
    let patch = checked(&json(&files.patch)).expect("a patch");
    assert_eq!(patch.fixes.iter().map(|f| f.find.as_str()).collect::<Vec<_>>(), [".heart", "nav > a"]);
    let proof = patch.proof.expect("a proof");
    assert_eq!((proof.before, proof.after, &proof.tasks["gift"]), (2, 5, &["0/2".to_string(), "2/2".to_string()]));
    assert_eq!(patch_of(&result(fixes())).proof, Some(proof));
    has(&read(&files.script), r"Save \{text:h3\}");
    // The long story of every step is in the replays. The numbers stay small.
    let first = &json(&files.result)["before"][0];
    assert_eq!((first.get("trace"), first.get("turns")), (None, None));
    let what: Vec<_> = first["stuck"].as_array().expect("a list").iter().map(|x| x["what"].as_str().unwrap_or_default()).collect();
    assert_eq!(what, ["blind", "blind", "blind", "lost"]);
    has(&read(&files.report), r#"href="replays\.html""#);
    assert!(!read(&files.replays).contains("<img src=x"));

    // Somebody who wants to keep the results in the repository can say so, and that stays.
    fs::write(config.out.join(".gitignore"), "").expect("written");
    save(&result(fixes()), &config).await.expect("files");
    assert_eq!(read(&config.out.join(".gitignore")), "");

    let none = Config { patch: dir.0.join("none/unsnag.patch.json"), out: dir.0.join("none"), ..Config::default() };
    save(&result(json!([])), &none).await.expect("files");
    assert_eq!(names(&none.out), all);
}
