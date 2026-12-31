//! What a visitor gets to see, what it may do, and who says whether it worked.

mod folder;
mod site;

use folder::Folder;
use pacenote::ai::Question;
use pacenote::engine::Open;
use pacenote::{Error, Result, js};
use serde_json::{Value, json};
use site::{Look, Scripted, page, page_with, scripted};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use unsnag::app::{App, side_by_side};
use unsnag::config::{Config, Read, Task, complete, load_config};
use unsnag::judge::{Told, judge};
use unsnag::patch::Fix;
use unsnag::states::States;
use unsnag::visit::{Errand, Visit, visit};

fn task() -> Value {
    json!({ "goal": "Buy it", "done": { "text": "Thank you" } })
}

fn read(c: Value) -> Result<Config> {
    complete(&c, Path::new("/shop"), false, "")
}

#[track_caller]
fn has(text: &str, pattern: &str) {
    assert!(js::re(pattern, "").is_match(text), "{pattern} is not in this:\n{text}");
}

/// What stands in the first brackets of this pattern
fn found(pattern: &str, text: &str) -> Option<String> {
    js::re(pattern, "").captures(text).map(|m| m[1].to_string())
}

#[test]
fn what_is_missing_in_unsnag_json_is_filled_in_and_what_is_wrong_is_said() {
    let c = read(json!({ "serve": "npm start", "tasks": [task(), { "goal": "x".repeat(80), "done": "It worked" }] })).unwrap();
    assert_eq!((c.tries, c.patch), (3, PathBuf::from("/shop/unsnag.patch.json")));
    assert_eq!(c.tasks.iter().map(|t| (t.start.as_str(), js::len(&t.name))).collect::<Vec<_>>(), [("/", 6), ("/", 60)]);
    assert_eq!(read(json!({ "site": "http://localhost:3000/", "reset": "/reset", "tasks": [task()] })).unwrap().parallel, 1);

    let bad = |more: Value, pattern: &str| {
        let mut c = json!({ "serve": "npm start", "tasks": [task()] });
        c.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        has(&read(c).expect_err(pattern).text, pattern);
    };
    bad(json!({ "serve": "" }), r#"needs "site""#);
    bad(json!({ "colour": 1 }), r#""colour" is not known"#);
    bad(json!({ "tasks": [{ "done": "x" }] }), r#"task 1 has no "goal""#);
    bad(json!({ "tasks": [{ "goal": "x" }] }), "how to tell that it worked");
    bad(json!({ "tasks": [{ "goal": "x", "done": { "texts": "y" } }] }), r#""texts" is not known in "done""#);
    bad(json!({ "tasks": [task(), task()] }), r#"two tasks are called "Buy it""#);
    bad(json!({ "site": "https://example.com" }), "public website.*--live");
    bad(json!({ "hosts": "pay.example.com" }), r#""hosts" has to be a list of websites"#);
    bad(json!({ "hosts": ["not a host"] }), r#""hosts" has to be a list of websites"#);
    assert!(complete(&json!({ "site": "https://example.com", "tasks": [] }), Path::new("."), true, "").unwrap().live);

    site::run(async {
        let dir = Folder::new("config");
        let load = async |name: &str| load_config(&dir.at(name), Read::default()).await;
        has(&load("unsnag.json").await.unwrap_err().text, "unsnag init");
        let main = dir.write("unsnag.json", "{ \"serve\": ");
        has(&load("unsnag.json").await.unwrap_err().text, "not valid JSON");
        dir.write("other.json", "{ \"colour\": 1 }");
        has(&load("other.json").await.unwrap_err().text, r#"other\.json: "colour" is not known"#);
        dir.write("unsnag.json", &json!({ "serve": "x", "tasks": [task()] }).to_string());
        let over = json!({ "tries": 5 }).as_object().unwrap().clone();
        assert_eq!(load_config(&main, Read { over, ..Read::default() }).await.unwrap().tries, 5);
        assert_eq!(load("unsnag.json").await.unwrap().cwd, dir.0);
    });
}

/// Not a test but a website: says how often it was asked. The next test starts it, once for every copy.
#[test]
#[ignore = "a website for another test"]
fn how_often() {
    let Ok(port) = std::env::var("PORT") else { return };
    let server = std::net::TcpListener::bind(format!("127.0.0.1:{port}")).unwrap();
    for (n, q) in server.incoming().enumerate() {
        let mut q = q.unwrap();
        let _ = q.read(&mut [0; 4096]);
        let n = (n + 1).to_string();
        let _ = write!(q, "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{n}", n.len());
    }
}

/// The command that starts this website
fn counter() -> String {
    format!("'{}' --ignored --exact how_often", std::env::current_exe().unwrap().display())
}

async fn ask(url: &str) -> String {
    reqwest::get(url).await.unwrap().text().await.unwrap()
}

#[test]
fn every_visitor_gets_a_fresh_copy_of_the_site() {
    site::run(async {
        let start = |c: Value| App::new(complete(&c, Path::new("."), false, "").unwrap());
        let app = start(json!({ "serve": counter(), "tasks": [] }));
        let visits = (0..4).map(|_| async {
            let copy = app.take().await?;
            let seen = (ask(&copy.url).await, ask(&copy.url).await, copy.url.clone());
            copy.stop().await;
            Ok(seen)
        });
        let seen = side_by_side(visits, 3).await.unwrap();
        // The first answer was used up by the question whether the copy is ready.
        assert!(seen.iter().all(|(a, b, _)| (a.as_str(), b.as_str()) == ("2", "3")), "{seen:?}");
        assert_eq!(seen.iter().map(|(.., url)| url).collect::<std::collections::HashSet<_>>().len(), 4);
        app.close().await;

        let one = start(json!({ "serve": counter(), "keep": true, "reset": "curl -s $SITE", "tasks": [] }));
        for n in ["3", "5"] {
            let copy = one.take().await.unwrap();
            assert_eq!(ask(&copy.url).await, n);
            copy.stop().await;
        }
        one.close().await;

        let broken = start(json!({ "serve": "echo \"no database\" && exit 3", "tasks": [] }));
        let why = broken.take().await.err().expect("it cannot start").text;
        assert!(why.contains("stopped right after its start") && why.contains("no database"), "{why}");
        broken.close().await;
    });
}

#[test]
fn the_judge_believes_the_page_not_the_visitor() {
    site::run(async {
        let cart = "<h1>Your cart</h1><p>2 × Blue mug</p><button aria-label=\"Order now\">→</button><p hidden>Sold out</p>";
        let s = site::site().page("/", page(cart)).page("/orders", page("<p>No orders yet</p>")).start().await;
        let p = site::browser().await.new_page(Open { plain: true, ..Open::default() }).await.unwrap();
        let ai =
            scripted(|q| json!({ "ok": q.text.contains("2 × Blue mug") && !q.text.contains("Order now"), "why": "as it stands there" }));
        let ask = async |done: Value, answer: &str| {
            p.goto(&format!("{}/?step=2", s.url)).await.unwrap();
            let task = Task::from(json!({ "name": "t", "goal": "g", "done": done }));
            judge(&p, &task, Told { answer, site: &s.url, ai: Some(&*ai), ..Told::default() }).await
        };
        let ok = async |done: Value, answer: &str| ask(done, answer).await.unwrap().ok;
        let why = async |done: Value| ask(done, "").await.unwrap().why;
        assert!(ok(json!({ "text": ["blue  mug", "your cart"], "not": "sold out" }), "").await);
        has(&why(json!({ "text": "Red mug" })).await, r#""Red mug" cannot be read at the end"#);
        has(&why(json!({ "not": "Blue mug" })).await, "can still be read");
        // Hidden names are not on the page as far as people are concerned.
        assert!(!ok(json!({ "text": "Order now" }), "").await);
        has(&why(json!({ "at": "/orders", "text": "Blue mug" })).await, "on /orders");
        assert!(ok(json!({ "url": "/?step=*" }), "").await);
        has(&why(json!({ "url": "/thanks" })).await, r"it ended on /\?step=2, not on /thanks");
        assert!(ok(json!({ "answer": "12.50" }), "It costs $12.50 now").await);
        assert!(!ok(json!({ "answer": r"/^\$?12[.,]50$/" }), "It costs $12.50 now").await);
        assert!(ok(json!({ "js": "fetch(\"/orders\").then((r) => r.ok)" }), "").await);
        assert!(!ok(json!({ "js": "document.title === \"x\"" }), "").await);
        has(&ask(json!({ "js": "nothing.there" }), "").await.unwrap_err().text, r#"The check of "t" does not run"#);
        assert_eq!(ai.seen().len(), 0);
        let r = ask(json!("Two blue mugs are in the cart"), "").await.unwrap();
        assert_eq!((r.ok, r.why.as_str(), r.spent.unwrap().calls), (true, "as it stands there", 1));
        p.close().await;
    });
}

/// A visitor with everything it needs
struct Shop {
    app: App,
    task: Task,
    states: Arc<States>,
}

impl Shop {
    fn new(site: &str, task: Value, hosts: &[&str]) -> Shop {
        let config = complete(&json!({ "site": site, "tasks": [task], "hosts": hosts }), Path::new("."), false, "").unwrap();
        let task = config.tasks[0].clone();
        Shop { app: App::new(config), task, states: Arc::default() }
    }

    async fn send(&self, ai: Arc<Scripted>, fixes: &[Fix]) -> Result<Visit> {
        let browser = site::browser().await;
        visit(Errand { fixes, states: Some(self.states.clone()), ..Errand::new(&browser, &self.app, &self.task, ai.clone(), ai) }).await
    }

    async fn go(&self, ai: Arc<Scripted>, fixes: &[Fix]) -> Visit {
        self.send(ai, fixes).await.unwrap()
    }
}

/// Everything the visitor was shown
fn views(ai: &Scripted) -> Vec<String> {
    ai.seen().into_iter().map(|q| q.text).collect()
}

fn into_cart() -> Value {
    json!({ "goal": "Put the tea into the cart", "done": { "text": "1 in the cart" } })
}

fn put() -> Vec<Fix> {
    site::fixes(json!([{ "find": ".buy", "set": { "role": "button", "aria-label": "Put {text:h3} into the cart" } }]))
}

#[test]
fn a_visitor_sees_the_page_like_other_ai_agents_do_acts_and_is_judged() {
    site::run(async {
        let tea = "<h1>Tea</h1><div class=\"card\"><h3>Green tea</h3><span class=\"buy\" onclick=\"document.querySelector('p').textContent='1 in the cart'\"><svg viewBox=\"0 0 9 9\"><path d=\"M1 1h7\"/></svg></span></div><p>Nothing in the cart</p>";
        let look = Look { style: ".buy{cursor:pointer;display:block;width:20px;height:20px}", ..Look::default() };
        let s = site::site().page("/", page_with(tea, look)).start().await;
        let shop = Shop::new(&s.url, into_cart(), &[]);
        let click = |q: &Question| {
            if q.text.contains("1 in the cart") {
                return json!("done it is in the cart");
            }
            let at = found(r"\[ref=(\d+)\] \[cursor=pointer\]", &q.text).or_else(|| found(r#"button "Put [^\n]*\[ref=(\d+)\]"#, &q.text));
            json!(format!("click {}", at.unwrap()))
        };
        let ai = scripted(click);
        let r = shop.go(ai.clone(), &[]).await;
        assert_eq!((r.ok, &*r.said, &*r.answer, r.steps, r.acts.len()), (true, "done", "it is in the cart", 2, 1));
        has(
            &views(&ai)[0],
            r#"- heading "Tea" \[level=1\] \[ref=\d+\]\n[\s\S]*- generic \[ref=\d+\] \[cursor=pointer\]\n[\s\S]*- paragraph \[ref=\d+\]: Nothing in the cart"#,
        );
        // Both pages it saw are kept, and what it did on them.
        let kept = |i: usize| shop.states.get(&r.turns[i].state).unwrap();
        assert_eq!([0, 1].map(|i| (kept(i).kind.clone(), r.turns[i].did.len())), [("/".into(), 1), ("/".into(), 0)]);
        assert_ne!(r.turns[0].state, r.turns[1].state);
        assert!(kept(0).html.contains("data-un-click"));

        // With a patch the same visitor sees a name, and the kept page is still the website's own.
        let ai = scripted(click);
        let f = shop.go(ai.clone(), &put()).await;
        assert!(f.ok, "{}", f.why);
        has(&views(&ai)[0], r#"- button "Put Green tea into the cart" \[ref=\d+\]"#);
        assert_eq!(f.turns[0].state, r.turns[0].state);
        assert_eq!(f.used, [0]);

        // Saying it does not make it true.
        let lie = shop.go(scripted(|_| json!("done all in the cart")), &[]).await;
        assert_eq!((lie.ok, &*lie.said), (false, "done"));
        has(&lie.why, "cannot be read at the end");
        let up = shop.go(scripted(|_| json!("fail there is no button")), &[]).await;
        assert_eq!((up.ok, &*up.said, &*up.why), (false, "fail", "there is no button"));
    });
}

#[test]
fn visitors_stay_on_the_website_and_passwords_are_not_kept() {
    site::run(async {
        let calls: Arc<Mutex<Vec<String>>> = Arc::default();
        let seen = calls.clone();
        let other = site::site().on("*", move |q| {
            seen.lock().unwrap().push(q.url.clone());
            page("<h1>Another website</h1>").into()
        });
        let other = other.start().await;
        // All names with this end are on the own computer, so two of them can be two websites.
        let away = other.url.replace("127.0.0.1", "pay.localhost");
        let home = format!(
            "<h1>Shop</h1><a href=\"{away}/pay\">Pay there</a><button onclick=\"location.href='{away}/sent'\">Send me there</button><input type=\"password\" value=\"hunter2222\" aria-label=\"Password\"><p>Thank you</p>"
        );
        let s = site::site().page("/", page(&home)).start().await;
        let here = s.url.replace("127.0.0.1", "shop.localhost");
        let press = |q: &Question, name: &str| {
            let at = found(&format!(r#""{name}" \[ref=(\d+)\]"#), &q.text);
            json!(format!("click {}", at.unwrap()))
        };
        let turn = AtomicUsize::new(0);
        let ai = scripted(move |q| match turn.fetch_add(1, Ordering::Relaxed) {
            0 => press(q, "Pay there"),
            1 => press(q, "Send me there"),
            _ => json!("done"),
        });
        let shop = Shop::new(&here, task(), &[]);
        let r = shop.go(ai.clone(), &[]).await;
        assert_eq!((r.ok, r.steps), (true, 3), "{}", r.why);
        let seen = views(&ai);
        has(&seen[1], r"pay\.localhost is not on the list of allowed websites");
        has(&seen[2], "so I went back");
        assert!(!seen.concat().contains("Another website"));
        assert!(!calls.lock().unwrap().contains(&"/pay".to_string()), "a link that leads away is not even opened");
        assert!(r.turns.iter().all(|t| shop.states.get(&t.state).unwrap().kind == "/"));
        assert!(shop.states.all().iter().all(|x| x.html.contains("Pay there") && !x.html.contains("hunter2222")));

        // Some websites really have a second one that belongs to them.
        let ai = scripted(move |q| if q.text.contains("Another website") { json!("done") } else { press(q, "Pay there") });
        Shop::new(&here, task(), &["pay.localhost"]).go(ai.clone(), &[]).await;
        has(views(&ai).last().unwrap(), "heading \"Another website\"");
    });
}

#[test]
fn a_visitor_never_looks_before_the_fixes_are_in_no_matter_how_slow_the_page_is() {
    site::run(async {
        // Finding the button takes 25 ms, as on a huge page, and the list is drawn again a while after the press.
        let script = r"
    const all = Document.prototype.querySelectorAll;
    Document.prototype.querySelectorAll = function (q) { if (/buy/.test(q)) for (const t = performance.now(); performance.now() - t < 25;); return all.call(this, q); };
    const draw = (n) => { document.querySelector('main').innerHTML = '<h3>Green tea</h3><span class=buy></span><p>' + n + ' in the cart</p>'; };
    document.addEventListener('click', (e) => { if (e.target.matches('.buy')) setTimeout(draw, 400, 1); });
    draw(0);";
        let look = Look { style: ".buy{cursor:pointer;display:block;width:20px;height:20px}", script, ..Look::default() };
        let s = site::site().page("/", page_with("<main></main>", look)).start().await;
        let ai = scripted(|q| {
            if q.text.contains("1 in the cart") {
                return json!("done");
            }
            let at = found(r#"button "Put Green tea[^\n]*\[ref=(\d+)\]"#, &q.text);
            json!(format!("click {}", at.unwrap_or_default()))
        });
        let r = Shop::new(&s.url, into_cart(), &[]).go(ai.clone(), &put()).await;
        let seen = views(&ai);
        assert_eq!((r.ok, seen.len()), (true, 2), "{}\n{}", r.why, seen.join("\n---\n"));
        for v in seen {
            has(&v, "button \"Put Green tea into the cart\"");
        }
    });
}

#[test]
fn an_ai_that_does_not_answer_is_no_fault_of_the_website() {
    site::run(async {
        let s = site::site().page("/", page("<p>Thank you</p>")).start().await;
        let shop = Shop::new(&s.url, task(), &[]);
        let n = Arc::new(AtomicUsize::new(0));
        let count = n.clone();
        let tired = site::moody("scripted", move |_| {
            if count.fetch_add(1, Ordering::Relaxed) < 2 { Err(Error::new("overloaded")) } else { Ok(json!("done")) }
        });
        let r = shop.go(tired, &[]).await;
        assert_eq!((r.ok, n.load(Ordering::Relaxed)), (true, 3));
        let poor = site::moody("scripted", |_| Err(Error::new("no money left")));
        has(&shop.send(poor, &[]).await.unwrap_err().text, "does not answer: .*no money left");
    });
}
