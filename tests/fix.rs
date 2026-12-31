//! From knowing why visitors get stuck to a checked fix: writing it, finding what is wrong with it, and throwing away what is not good.

mod shop;
mod site;
mod tea;

use pacenote::ai::Question;
use pacenote::js;
use serde_json::{Value, json};
use shop::wrote;
use site::{Look, Scripted, page_with, scripted};
use std::sync::{Arc, Mutex};
use tea::{DONE, GOAL, card, curious, trip};
use unsnag::fix::{Goals, Purse, Write, Written, choose, review, truth, write};
use unsnag::improve::{Event, On};
use unsnag::probe::{Probe, probe};
use unsnag::safe::{painter, rules, same_look};
use unsnag::states::{Frozen, State, States};

fn add() -> Value {
    json!({ "page": "/", "find": ".add", "set": { "aria-label": "Put {text:h3} into the cart" }, "why": "A cart without a name" })
}

fn heart() -> Value {
    json!({ "page": "/", "find": ".heart", "set": { "role": "button", "aria-label": "Remember {text:h3}", "aria-pressed": "{is:.on}" }, "why": "A heart without a name" })
}

/// The heart, but nothing ever looks like it was pressed.
fn cold() -> Value {
    let mut fix = heart();
    fix["set"]["aria-pressed"] = json!("{is:.hot}");
    fix
}

fn goals(name: &str, goal: &str) -> Goals {
    [(name.to_string(), goal.to_string())].into()
}

fn finds(pattern: &str, text: &str) -> bool {
    js::re(pattern, "").is_match(text)
}

/// The number that stands in a text
fn number(pattern: &str, text: &str) -> usize {
    js::re(pattern, "").captures(text).unwrap_or_else(|| panic!("{pattern} is not in {text}"))[1].parse().unwrap()
}

#[test]
fn every_mistake_in_a_patch_is_found_and_said_exactly() {
    site::run(async {
        let s = tea::shop().await;
        let (states, ..) = trip(&s.url, curious(), DONE).await;
        let (browser, pages) = (site::browser().await, states.all());
        let say = async |fixes: Value, goals: &Goals| {
            let r = review(&browser, &pages, &site::fixes(fixes), goals).await.unwrap();
            let notes: Vec<_> = r.notes.iter().map(|n| format!("{} {} {}", n.fix, if n.hard { "!" } else { "?" }, n.text)).collect();
            (notes.join("\n"), r)
        };
        let none = Goals::new();
        let (text, good) = say(json!([add(), heart()]), &none).await;
        assert_eq!((text.as_str(), &good.hits), ("", &vec![6, 6]));
        // The examples are as different as they can be: another row, and a heart that is on.
        let samples: Vec<_> = good.samples.iter().map(|x| json!([x.set.get("aria-label"), x.set.get("aria-pressed"), x.near])).collect();
        let want = json!([
            ["Put Green tea into the cart", null, "Green tea"],
            ["Put Black tea into the cart", null, "Black tea"],
            ["Remember Green tea", "false", "Green tea"],
            ["Remember Green tea", "true", "Green tea"],
            ["Remember Black tea", "false", "Black tea"]
        ]);
        assert_eq!(json!(samples), want);
        // What still has no name: the link with a picture, and the button to delete.
        let mut open: Vec<_> = good.open.iter().map(|o| js::re("/about|del", "").find(&o.text).unwrap().as_str()).collect();
        open.sort_unstable();
        assert_eq!(open, ["/about", "del"]);
        // The kept page is the one of the website, without the fix.
        assert!(!good.samples.iter().any(|x| finds("aria-label|role=", &x.html)));

        let ada = goals("x", "Buy a present for Ada");
        for (fix, pattern, goals) in [
            (json!({ "find": ".buy", "set": { "role": "button" } }), r#"^0 ! "\.buy" finds nothing on 3 pages that were looked at"#, &none),
            (
                json!({ "page": "/cart", "find": ".add", "set": { "aria-label": "Add" } }),
                r"^0 ! no page /cart was seen\. The pages are /",
                &none,
            ),
            (json!({ "find": ".add", "set": { "onclick": "x" } }), r#"^0 ! "onclick" may not be set"#, &none),
            (json!({ "find": ".add[", "set": { "aria-label": "Add" } }), "^0 !", &none),
            (cold(), r#"^0 ! aria-pressed is "false" every single time, on 6 elements on 3 pages"#, &none),
            (
                json!({ "find": ".add", "set": { "aria-label": "Add to the cart" } }),
                r#"^0 \? 2 different things on one page are all called "Add to the cart""#,
                &none,
            ),
            (
                json!({ "find": ".add", "set": { "aria-label": "Buy {text:h3} for Ada" } }),
                r#"^0 ! "Ada" is only in one of the tasks"#,
                &ada,
            ),
        ] {
            let (text, _) = say(json!([fix]), goals).await;
            assert!(finds(pattern, &text), "{text}");
        }
        // A word of the task that stands on the page is fine.
        let other = json!([{ "find": ".add", "set": { "aria-label": "Put Green or other tea into the cart: {text:h3}" } }]);
        assert_eq!(say(other, &goals("x", "Buy the Green tea")).await.0, "");
        let twice = say(json!([add(), { "find": ".card .add", "set": { "aria-label": "Take {text:h3}" } }]), &none).await.0;
        assert!(twice.starts_with("0 ! later fixes in the list set the same things"), "{twice}");
    });
}

#[test]
fn the_fixer_is_told_what_is_wrong_repairs_it_and_what_it_cannot_repair_goes() {
    site::run(async {
        let s = tea::shop().await;
        let browser = site::browser().await;
        let (states, app, v) = trip(&s.url, curious(), DONE).await;
        let visits = [v];
        let proofs = probe(Probe::new(&browser, &app, &states, &visits)).await.unwrap();
        let pages = states.all();
        let lie = || json!({ "page": "/", "find": ".del", "set": { "aria-label": "Show more" }, "why": "x" });
        let checker = scripted(|q: &Question| {
            let all = js::fancy(r#"^(\d+)\. (?:(?!^\d+\.)[\s\S])*?="Show more""#, "m");
            let wrong = all
                .captures_iter(&q.text)
                .map(|m| json!({ "number": m.unwrap().get(1).unwrap().as_str().parse::<usize>().unwrap(), "why": "it deletes the cart" }));
            json!({ "wrong": wrong.collect::<Vec<_>>() })
        });
        let events: Arc<Mutex<Vec<Event>>> = Arc::default();
        let kept = events.clone();
        let on: On = Arc::new(move |e| kept.lock().unwrap().push(e));
        let go = async |fixer: &Scripted, fixes: Value, tries: usize| -> Written {
            let o = Write {
                browser: &browser,
                pictures: None,
                pages: &pages,
                visits: &visits,
                goals: &goals("tea", GOAL),
                proofs: &proofs,
                fixes: &site::fixes(fixes),
                ai: fixer,
                checker: &*checker,
                tries,
                on: Some(on.clone()),
                signal: None,
            };
            write(o).await.unwrap()
        };
        let finds_of = |r: &Written| r.fixes.iter().map(|f| f.find.clone()).collect::<Vec<_>>();

        let clever = scripted(move |q| {
            if !q.text.starts_with("YOUR PATCH") {
                return json!({ "drop": [], "fixes": [wrote(&add()), wrote(&cold()), wrote(&lie())] });
            }
            // It has to know which number is wrong and why.
            let state = number(r#"fix (\d+): aria-pressed is "false" every single time"#, &q.text);
            let del = number(r#"fix (\d+): "Show more" is not true for .*it deletes the cart"#, &q.text);
            let about = json!({ "page": "/", "find": "nav a", "set": { "aria-label": "About us" } });
            json!({ "drop": [state, del], "fixes": [wrote(&heart()), wrote(&about)] })
        });
        let r = go(&clever, json!([]), 2).await;
        assert_eq!(finds_of(&r), [".add", ".heart", "nav a"]);
        assert_eq!(r.fixes[1].set["aria-pressed"], "{is:.on}");
        assert_eq!((r.dropped.len(), clever.seen().len(), checker.seen().len()), (0, 2, 2));
        assert!(r.axe.after < r.axe.before, "{:?}", r.axe);
        let happened: Vec<_> = events.lock().unwrap().iter().filter(|e| !matches!(e, Event::Writing { .. })).cloned().collect();
        assert!(matches!(happened[..], [Event::Checked { .. }, Event::Repairing { .. }, Event::Checked { .. }]), "{happened:?}");
        // What it was given: the HTML with the pictures described, what an agent sees, what was tried out, and how the visit went.
        let seen = clever.seen();
        let (system, text) = (&seen[0].system, &seen[0].text);
        assert!(system.contains("======== PAGE / "));
        let at = number(r#"class="heart" ~ref=(\d+)"#, system);
        assert!(system.contains(&format!("- generic [~ref={at}] [cursor=pointer]")));
        assert!(system.contains("pressing it again takes it all back: it is a switch"));
        assert!(text.contains(&format!("WANTED: {GOAL}")));
        assert!(finds(r"THESE STILL HAVE NO NAME OR ROLE[\s\S]*about", &seen[1].text));

        // Somebody who does not listen: what is wrong is thrown away after two chances, the rest stays.
        let deaf = scripted(move |q| {
            if q.text.starts_with("YOUR PATCH") {
                return json!({ "drop": [], "fixes": [] });
            }
            let nothing = json!({ "find": ".nothing", "set": { "role": "button" } });
            json!({ "drop": [], "fixes": [wrote(&add()), wrote(&lie()), wrote(&cold()), wrote(&nothing)] })
        });
        let d = go(&deaf, json!([]), 2).await;
        assert_eq!(deaf.seen().len(), 3);
        // Only the state was wrong with the heart, so its name stays.
        let kept: Vec<_> = d.fixes.iter().map(|f| json!([f.find, f.set.keys().collect::<Vec<_>>()])).collect();
        assert_eq!(json!(kept), json!([[".add", ["aria-label"]], [".heart", ["role", "aria-label"]]]));
        assert_eq!(d.dropped.iter().map(|x| x.fix.find.as_str()).collect::<Vec<_>>(), [".del", ".nothing"]);
        assert!(d.dropped[0].why.contains("it deletes the cart"), "{}", d.dropped[0].why);

        // Going on with a patch: it can be asked to drop something, and a new fix for the same place takes over the old one.
        let next = scripted(|q| {
            assert!(finds(r"THE FIXES THERE ARE NOW[\s\S]*1\. .*\.add[\s\S]*2\. .*\.heart", &q.text), "{}", q.text);
            let mut buy = add();
            buy["set"]["aria-label"] = json!("Buy {text:h3}");
            json!({ "drop": [2], "fixes": [wrote(&buy)] })
        });
        let n = go(&next, json!([add(), heart()]), 0).await;
        assert_eq!(finds_of(&n), [".add"]);
        assert_eq!(n.fixes[0].set["aria-label"], "Buy {text:h3}");
    });
}

#[test]
fn nobody_notices_a_fix_and_no_rule_for_accessible_websites_is_broken() {
    site::run(async {
        let style = ".heart{cursor:pointer}[aria-label]:hover::after{content:attr(aria-label)}.heart[role=button]{outline:1px solid}";
        let script = "document.querySelector('.heart').onclick = () => {}";
        let html = page_with(&format!("<h1>Tea</h1><main>{}</main>", card("Green tea")), Look { title: "Tea", style, script });
        let s = site::site().page("/", html).start().await;
        let (states, ..) = trip(&s.url, |_| json!("fail no"), DONE).await;
        let (browser, pages) = (site::browser().await, states.all());
        // Many sites show the hidden name under the mouse. Then a fix is not hidden any more.
        let look = async |fixes: Value| same_look(&browser, &pages, &site::fixes(fixes), None).await.unwrap();
        let seen = look(json!([add(), { "find": ".heart", "set": { "role": "switch", "aria-checked": "{is:.on}" } }])).await;
        assert_eq!(seen.iter().map(|n| n.fix).collect::<Vec<_>>(), [0]);
        let why = "people would notice it on /: the style rule \"[aria-label]:hover::after\" reacts to it";
        assert!(seen[0].text.contains(why), "{}", seen[0].text);
        let seen = look(json!([{ "find": "h3", "set": { "aria-level": "2" } }, { "find": ".heart", "set": { "role": "button" } }])).await;
        assert_eq!(seen.iter().map(|n| n.fix).collect::<Vec<_>>(), [1]);
        assert!(look(json!([])).await.is_empty());

        let judge = async |fixes: Value| rules(&browser, &pages, &site::fixes(fixes)).await.unwrap();
        let bad = judge(json!([add(), { "find": ".heart", "set": { "role": "checkbox", "aria-label": "Remember {text:h3}" } }])).await;
        assert!(!bad.notes.is_empty() && bad.notes.iter().all(|n| n.fix == 1), "{:?}", bad.notes);
        assert!(bad.notes[0].text.contains("aria-required-attr"), "{}", bad.notes[0].text);
        let good = judge(json!([add()])).await;
        assert!(good.notes.is_empty() && good.axe.after < good.axe.before, "{good:?}");
    });
}

#[test]
fn the_text_of_a_picture_is_not_taken_for_a_change_of_the_page() {
    site::run(async {
        let Some(pictures) = painter().await else { return println!("needs Chrome") };
        let tea = r#"<h1>Tea</h1><main><a href="/green"><img src="/green.png"></a><p>Green tea, <b class="new">new</b></p></main>"#;
        let s = site::site().page("/", page_with(tea, Look { title: "Tea", ..Look::default() })).start().await;
        let (states, ..) = trip(&s.url, |_| json!("fail no"), DONE).await;
        let (browser, pages) = (site::browser().await, states.all());
        let text = site::fixes(json!([{ "find": "img", "set": { "alt": "A cup of green tea" } }]));
        assert_eq!(same_look(&browser, &pages, &text, Some(&pictures)).await.unwrap(), []);
        // The fixes were really there when the page was painted.
        let look = "(() => { const i = document.querySelector('img'); return [i.alt, i.complete && i.naturalWidth]; })()";
        let open = Frozen { fixes: &text, ..Default::default() };
        let seen = States::open(&pictures, &pages, |p, _| async move { p.eval(look).await }, open).await.unwrap();
        assert_eq!(seen[0], json!(["A cup of green tea", 1]));
        s.close();
        pictures.close().await;
    })
}

#[test]
fn of_many_pages_of_one_kind_the_ones_with_something_new_are_taken() {
    let s = |html: &str, seen| Arc::new(State { html: html.into(), seen, ..State::default() });
    let all = [
        s("<p class=\"a\">", 1),
        s("<p class=\"a\"><p class=\"b\">", 9),
        s("<p class=\"a\"><p class=\"b\">x", 5),
        s("<p class=\"a\"><p class=\"menu\"><p class=\"open\">", 1),
        s("<p class=\"c\">", 1),
    ];
    let taken: Vec<_> = choose(&all, 4).iter().map(|x| all.iter().position(|s| Arc::ptr_eq(s, x)).unwrap()).collect();
    assert_eq!(taken, [1, 3, 4]);
    assert_eq!(choose(&all, 1).len(), 2);
}

#[test]
fn nothing_is_asked_when_there_is_nothing_to_check() {
    site::run(async {
        let ai = scripted(|_| panic!("asked"));
        assert_eq!(truth(&*ai, &[], &[], &Purse::default()).await.unwrap(), []);
    });
}
