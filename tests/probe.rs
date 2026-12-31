//! From being stuck to knowing why: what visitors did, what the controls do when they are pressed, and whether it was luck.

mod site;

use pacenote::ai::Question;
use pacenote::js;
use serde_json::{Value, json};
use site::{Look, page, page_with, scripted};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use unsnag::app::App;
use unsnag::config::complete;
use unsnag::probe::{Probe, changes, probe, proof_text, ways};
use unsnag::snags::{places, snags_of, story};
use unsnag::states::States;
use unsnag::stats::{Tries, chance, compare};
use unsnag::visit::{Errand, Visit, visit};
use url::Url;

fn icon(d: &str) -> String {
    format!("<svg viewBox=\"0 0 9 9\"><path d=\"{d}\"/></svg>")
}

fn card(name: &str) -> String {
    format!(
        "<div class=\"card\"><h3>{name}</h3><span class=\"heart\">{}</span><button class=\"add\">{}</button></div>",
        icon("M1 1h7"),
        icon("M4 1v7")
    )
}

/// Hearts are switches, and only their color says so. The buttons have no names.
fn tea() -> String {
    let body = format!(
        "<h1>Tea</h1><nav><a href=\"/about\">{}</a></nav>{}{}<p>Nothing in the cart</p><button class=\"del\">{}</button>",
        icon("M2 2l5 5"),
        card("Green tea"),
        card("Black tea"),
        icon("M1 8h7")
    );
    let style = ".heart,.add{cursor:pointer;display:inline-block;width:20px;height:20px}.heart.on{color:red}";
    let script = "document.addEventListener('click', (e) => { const h = e.target.closest('.heart'), a = e.target.closest('.add'), d = e.target.closest('.del'); if (h) h.classList.toggle('on'); if (a) document.querySelector('p').textContent = a.closest('.card').querySelector('h3').textContent + ' is in the cart'; if (d) fetch('/clear', { method: 'DELETE' }); });";
    page_with(&body, Look { title: "Tea shop", style, script })
}

/// Lets a scripted visitor onto the site, and keeps what it saw.
async fn trip(site: &str, script: impl Fn(&Question) -> Value + Send + Sync + 'static, done: &str) -> (Arc<States>, App, Visit) {
    let task = json!({ "name": "tea", "goal": "Put the green tea into the cart", "done": { "text": done } });
    let config = complete(&json!({ "site": site, "tasks": [task] }), Path::new("."), false, "").unwrap();
    let (task, app, states) = (config.tasks[0].clone(), App::new(config), Arc::new(States::default()));
    let judge = scripted(|_| json!({ "ok": true, "why": "" }));
    let browser = site::browser().await;
    let v = visit(Errand { states: Some(states.clone()), ..Errand::new(&browser, &app, &task, scripted(script), judge) }).await.unwrap();
    (states, app, v)
}

/// Boxes have a ref too. What can be pressed shows a hand.
fn number(text: &str, line: &str) -> String {
    let hand = if line.contains("generic") { r" \[cursor=pointer\]" } else { "" };
    js::re(&format!(r"{line}[^\n]*\[ref=(\d+)\]{hand}"), "").captures(text).unwrap()[1].into()
}

/// Presses the heart twice, because nothing in the text tells that it worked, and then takes the button.
fn curious() -> impl Fn(&Question) -> Value + Send + Sync + 'static {
    let n = AtomicUsize::new(0);
    move |q| match n.fetch_add(1, Ordering::Relaxed) {
        0 | 1 => json!(format!("click {}", number(&q.text, "- generic"))),
        2 => json!(format!("click {}", number(&q.text, "- button"))),
        _ => json!("done it is in the cart"),
    }
}

/// `v` with these keys instead of its own
fn with(v: &Value, other: Value) -> Visit {
    let mut v = v.clone();
    v.as_object_mut().unwrap().extend(other.as_object().unwrap().clone());
    serde_json::from_value(v).unwrap()
}

#[test]
fn where_visitors_got_stuck_can_be_seen_from_what_they_did() {
    let act = |css: &str| json!({ "cmd": { "verb": "click", "i": 1 }, "ok": true, "idle": true, "print": { "css": css, "name": "", "hints": "heart" } });
    let turn = |state: usize, acts: usize, did: Value| json!({ "url": format!("http://x/item/{state}?a=1"), "title": "", "state": state.to_string(), "acts": acts, "did": [did], "fixes": [] });
    let clicked = || json!({ "i": 1, "ok": true, "say": "clicked it" });
    let heart = ".h:nth-of-type(1)";
    let turns = json!([
        turn(1, 0, clicked()),
        turn(1, 1, clicked()),
        turn(1, 2, clicked()),
        turn(1, 3, clicked()),
        turn(2, 3, json!({ "ok": false, "say": "there is no \"Save\"" }))
    ]);
    let v = json!({ "task": "a", "ok": false, "done": false, "said": "done", "why": "nothing was saved", "steps": 5, "turns": turns, "acts": [act(heart), act(heart), act(heart)] });
    let first = with(&v, json!({}));
    let snags: Vec<_> = snags_of(&first).into_iter().map(|s| (s.what.to_string(), s.turn)).collect();
    let want = [("blind", 0), ("blind", 1), ("again", 2), ("circles", 3), ("missed", 4), ("believed", 4)];
    assert_eq!(snags, want.map(|(what, turn)| (what.to_string(), turn)));

    let end = |more: Value| {
        let mut other = json!({ "turns": [turn(1, 0, clicked())], "acts": [] });
        other.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        snags_of(&with(&v, other)).into_iter().map(|s| s.what.to_string()).collect::<Vec<_>>()
    };
    assert!(end(json!({ "ok": true })).is_empty());
    assert_eq!(end(json!({ "done": true })), ["unsure"]);
    assert_eq!(end(json!({ "said": "fail", "why": "I do not know" })), ["lost"]);
    assert_eq!(end(json!({ "said": "fail", "why": "not finished after 20 steps" })), ["late"]);

    // The same thing in another row, or for another product, is the same place.
    let mut far = turn(1, 0, clicked());
    far["url"] = json!("http://x/item/77");
    let w = with(&v, json!({ "task": "b", "turns": [far], "acts": [act(".h:nth-of-type(9)")] }));
    let worst = &places(&[first.clone(), w])[0];
    assert_eq!((worst.page.as_str(), worst.css.as_str(), worst.visits, worst.count, worst.hint.as_str()), ("/item/*", ".h", 2, 4, "heart"));
    assert_eq!((json!(worst.what), &worst.tasks), (json!({ "blind": 3, "again": 1 }), &vec!["a".to_string(), "b".to_string()]));
    let told = story(&first, "Save it");
    assert!(told.starts_with("WANTED: Save it\n- on /item/1?a=1: clicked it {.h:nth-of-type(1) \"heart\"} (3 times)"), "{told}");
    assert!(told.ends_with("It failed: nothing was saved"), "{told}");
}

#[test]
fn what_is_unclear_is_pressed_in_a_copy_and_what_happens_is_written_down() {
    site::run(async {
        let about = page_with("<h1>About us</h1><a href=\"/\">Tea</a>", Look { title: "About", ..Look::default() });
        let s = site::site().page("/", tea()).page("/about", about).page("DELETE /clear", "ok").start().await;
        let (states, app, v) = trip(&s.url, curious(), "Green tea is in the cart").await;
        assert_eq!((v.ok, v.steps), (true, 4), "{}", v.why);
        assert_eq!(snags_of(&v).iter().map(|x| x.what.to_string()).collect::<Vec<_>>(), ["blind", "blind"]);
        // Three different pages were seen: as it is, with a red heart, and with something in the cart. The shortest way to each is known.
        let visits = [v];
        let mut far: Vec<_> = ways(&visits).values().map(|w| w.acts.len()).collect();
        far.sort_unstable();
        assert_eq!(far, [0, 1, 3]);
        let browser = site::browser().await;
        let proofs = probe(Probe::new(&browser, &app, &states, &visits)).await.unwrap();
        let of = |find: &str| proofs.iter().filter(|p| p.html.contains(find)).collect::<Vec<_>>();
        assert_eq!([of("heart").len(), of("add").len(), of("/about").len()], [2, 2, 1], "{proofs:#?}");
        let (heart, add) = (of("heart")[0], of("add")[0]);
        assert_eq!(heart.again, "back");
        assert!(js::re("heart.*heart on", "s").is_match(&heart.changed[0]), "{:?}", heart.changed);
        assert_eq!((add.again.as_str(), add.to.as_str()), ("nothing", ""));
        assert!(proof_text(add).contains("pressing it again changes nothing more"));
        assert_eq!(of("/about")[0].to, "/about \"About\"");
        assert_eq!(of("del")[0].sent, ["DELETE /clear"]);
        assert!(proof_text(of("del")[0]).contains("pressing it sends DELETE /clear"));
        // The page right after it is kept, as if somebody had been there.
        assert!(states.get(&heart.state).unwrap().html.contains("heart on"));
        // What is known already is not tried again.
        assert_eq!(probe(Probe { known: &proofs, ..Probe::new(&browser, &app, &states, &visits) }).await.unwrap(), []);
        // On a website in real use nothing is pressed at all.
        assert_eq!(probe(Probe { live: true, ..Probe::new(&browser, &app, &states, &visits) }).await.unwrap(), []);
    });
}

#[test]
fn a_control_that_leads_to_another_website_says_so_and_nobody_goes_on_there() {
    site::run(async {
        let calls: Arc<Mutex<Vec<String>>> = Arc::default();
        let seen = calls.clone();
        let other = site::site().on("*", move |q| {
            seen.lock().unwrap().push(q.url.clone());
            page("<button class=\"go\">Buy</button>").into()
        });
        let other = other.start().await;
        let away = other.url.replace("127.0.0.1", "pay.localhost");
        let home = format!(
            "<a href=\"{away}/link\" class=\"out\">{}</a><button class=\"go\" onclick=\"location.href='{away}/'\">{}</button><p>Shop</p>",
            icon("M1 1h7"),
            icon("M4 1v7")
        );
        let s = site::site().page("/", page(&home)).start().await;
        let here = s.url.replace("127.0.0.1", "shop.localhost");
        let (states, app, v) = trip(&here, |_| json!("done"), "Shop").await;
        let kept = states.all().len();
        let proofs = probe(Probe::new(&site::browser().await, &app, &states, &[v])).await.unwrap();
        let host = Url::parse(&away).unwrap().port().unwrap();
        let mut all: Vec<_> = proofs.iter().map(|p| (p.to.clone(), p.again.clone(), p.sent.len())).collect();
        all.sort();
        let to = |path: &str| (format!("another website, pay.localhost:{host}{path}"), String::new(), 0);
        assert_eq!(all, [to("/"), to("/link")]);
        assert!(proof_text(&proofs[0]).contains("pressing it opens another website, pay.localhost"));
        assert!(!calls.lock().unwrap().contains(&"/link".to_string()));
        assert_eq!(states.all().len(), kept);
    });
}

fn lines(all: &[&str]) -> Vec<String> {
    all.iter().map(|l| l.to_string()).collect()
}

#[test]
fn two_lists_of_lines_show_what_is_different() {
    let c = changes(&lines(&["<body>", " <p>one", " <p>two"]), &lines(&["<body>", " <p>one", " <p>three", " <b>new"]), 8, 0);
    assert_eq!(c, ["<p>two is now <p>three", "new: <b>new"]);
    assert!(changes(&lines(&["a", "b"]), &lines(&["a", "b"]), 8, 0).is_empty());
}

#[test]
fn how_likely_it_is_that_it_was_only_luck() {
    // (how many worked, how many tries), before and after
    let t = |before: (usize, usize), after: (usize, usize)| {
        let row = |(ok, all)| (0..all).map(|i| i < ok).collect::<Vec<_>>();
        Tries { task: String::new(), before: row(before), after: row(after) }
    };
    let near = |tasks: &[Tries], p: f64| assert!((chance(tasks) - p).abs() < 1e-9, "{} instead of {p}", chance(tasks));
    // One task, 0 of 3 before and 3 of 3 after: one way out of 20 to share out three successes.
    near(&[t((0, 3), (3, 3))], 1.0 / 20.0);
    near(&[t((0, 3), (3, 3)), t((0, 3), (3, 3))], 1.0 / 400.0);
    // Fisher's tea: 3 of 4 right.
    near(&[t((1, 4), (3, 4))], 17.0 / 70.0);
    near(&[t((3, 3), (3, 3))], 1.0);
    near(&[t((3, 3), (0, 3))], 1.0);
    near(&[], 1.0);
    // Not the same number of tries on both sides is fine as well.
    near(&[t((0, 1), (2, 2))], 1.0 / 3.0);

    let v = |task: &str, ok: bool, steps: usize| Visit { task: task.into(), ok, steps, ..Visit::default() };
    let (before, after) = ([v("a", false, 9), v("b", true, 4)], [v("a", true, 3), v("b", true, 2)]);
    let c = compare(&before.iter().collect::<Vec<_>>(), &after.iter().collect::<Vec<_>>());
    assert_eq!((c.before.ok, c.before.tries, c.before.rate, c.before.steps, c.after.ok, c.after.steps), (1, 2, 0.5, 13, 2, 5));
    assert_eq!(
        json!(c.tasks),
        json!([{ "task": "a", "before": [false], "after": [true] }, { "task": "b", "before": [true], "after": [true] }])
    );
}
