//! The first look, without an AI.

mod folder;
mod site;

use folder::Folder;
use pacenote::engine::Browser;
use serde_json::json;
use site::{Look, Said, page, page_with};
use std::sync::{Arc, Mutex};
use unsnag::config::Config;
use unsnag::scan::{Finding, Quick, Scan, UNCLEAR, Walk, crawl, look, scan};

const SHAPE: &str = "<svg viewBox=\"0 0 9 9\"><path d=\"M1 1h7\"/></svg>";

fn has<'a>(r: &'a Scan, what: &str, find: &str) -> &'a Finding {
    let all = || r.findings.iter().map(|f| format!("{} {}", f.what, f.find)).collect::<Vec<_>>().join("\n");
    r.findings.iter().find(|f| f.what == what && f.find == find).unwrap_or_else(|| panic!("{what} {find} is not in\n{}", all()))
}

#[test]
fn everything_that_does_not_say_what_it_is_gets_found_and_why() {
    site::run(async {
        let body = format!(
            r#"<a href="/about">About us</a>
      <div class="card" onclick="go()">{SHAPE}</div><div class="card" onclick="go()">{SHAPE}</div>
      <button class="ib big">{SHAPE}</button><button title="Help me">{SHAPE}</button>
      <input class="mail" type="text"><label>Name <input type="text"></label>
      <button class="plus">+</button><button>OK</button>
      <button class="tab active">Red</button><button class="tab">Blue</button><button class="tab active" aria-pressed="true">Green</button>
      <div class="row"><span>Tea</span><button class="gone">Take out</button></div>
      <a href="/about" class="star" data-kind="rate">{SHAPE}</a>"#
        );
        let style = "div,button{cursor:pointer}.row{cursor:default}.gone{display:none}.row:hover .gone{display:inline}";
        let s = site::site()
            .page("/", page_with(&body, Look { style, script: "function go(){}", ..Look::default() }))
            .page("/about", page_with("<h1>About</h1><a href=\"/\">Home</a>", Look { title: "About", ..Look::default() }))
            .start()
            .await;
        let browser = site::browser().await;
        let r = look(&browser, &s.url, Walk::default()).await.unwrap();
        assert_eq!(has(&r, "role", "div.card").count, 2);
        assert_eq!(has(&r, "name", "button.ib.big").count, 1);
        assert_eq!(has(&r, "name", "a.star").count, 1);
        assert_eq!(has(&r, "field", "input.mail").count, 1);
        assert_eq!(has(&r, "sign", "button.plus").name, "+");
        assert_eq!(has(&r, "mouse", "button.gone").name, "Take out");
        // One is on and says so, one is on and only looks like it.
        let tab = has(&r, "state", "button.tab");
        assert_eq!((tab.count, tab.mark.as_str()), (1, "active"));
        // What is clear is not in the list: the link, OK, the field with a label, the picture with a title.
        assert!(!r.findings.iter().any(|f| ["About us", "OK", "Name", "Help me"].iter().any(|n| f.name.contains(n))));
        assert_eq!(r.pages.iter().map(|p| (p.path.as_str(), p.title.as_str())).collect::<Vec<_>>(), [("/", "Test"), ("/about", "About")]);
        assert_eq!((r.site.as_str(), r.controls - r.clear), (s.url.as_str(), 8));
        // The worst comes first.
        let rank: Vec<_> = r.findings.iter().map(|f| UNCLEAR.iter().position(|(what, _)| *what == f.what).unwrap()).collect();
        assert!(rank.is_sorted(), "{rank:?}");

        // With fixes in it there is less to find.
        let fixes = site::fixes(json!([
            { "find": ".card", "set": { "role": "button", "aria-label": "Card {index}" } },
            { "find": ".tab", "set": { "aria-pressed": "{is:.active}" } },
        ]));
        let fixed = look(&browser, &s.url, Walk { fixes: &fixes, ..Walk::default() }).await.unwrap();
        assert_eq!(fixed.controls - fixed.clear, 5, "{:?}", fixed.findings);
    });
}

async fn paths(browser: &Browser, site: &str, o: Walk<'_>) -> pacenote::Result<Vec<String>> {
    Ok(crawl(browser, site, |_, _| async { Ok(1) }, o).await?.into_iter().map(|x| x.path).collect())
}

#[test]
fn it_sees_every_kind_of_page_but_not_the_same_kind_again_and_again_and_touches_nothing() {
    site::run(async {
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let word = |i: usize| &"abcdefghij"[i % 10..][..1];
        let many: String =
            (0..30).map(|i| format!("<a href=\"/item/{0}\">Item {0}</a><a href=\"/words/word-{1}\">w</a>", i + 1, word(i))).collect();
        let list = asked.clone();
        let s = site::site().on("*", move |q| {
            list.lock().unwrap().push(format!("{} {}", q.method, q.url));
            let many = if q.url == "/" { many.as_str() } else { "" };
            page(&format!(r#"<h1>{}</h1><a href="/">Home</a><a href="/list?page=2">More</a>{many}<a href="/logout">Leave</a><a href="/cart/add/3">Buy</a><a href="/file.pdf">PDF</a><a href="?action=delete">x</a><a href="https://other.example/">Other</a><a href="mailto:a@b.example">Mail</a><form method="post" action="/send"><button>Send</button></form>"#, q.url)).into()
        });
        let s = s.start().await;
        let browser = site::browser().await;
        let seen = crawl(&browser, &s.url, |p, _| async move { Ok(p.here().await?.title) }, Walk::default()).await.unwrap();
        let count = |f: &dyn Fn(&str) -> bool| seen.iter().filter(|x| f(&x.kind)).count();
        assert_eq!((count(&|k| k == "/item/*"), count(&|k| k.starts_with("/words/"))), (2, 3));
        assert!(seen.iter().any(|x| x.path == "/list?page=2"));
        let all = asked.lock().unwrap().join(" ");
        assert!(!["logout", "cart", "pdf", "delete", "POST"].iter().any(|x| all.contains(x)), "{all}");
        asked.lock().unwrap().clear();
        assert_eq!(paths(&browser, &s.url, Walk { max: 3, ..Walk::default() }).await.unwrap().len(), 3);
        assert!(asked.lock().unwrap().iter().filter(|a| !a.contains("favicon")).count() <= 3);
        // Where to begin can be said as well.
        let deep = Walk { start: vec!["/deep/inside".into()], max: 1, ..Walk::default() };
        assert_eq!(paths(&browser, &s.url, deep).await.unwrap(), ["/deep/inside"]);
        s.close();
        assert!(!paths(&browser, &s.url, Walk::default()).await.unwrap_err().text.is_empty());
    });
}

#[test]
fn a_page_that_breaks_does_not_stop_the_others_and_a_login_comes_first() {
    site::run(async {
        let s = site::site()
            .on("/", |q| {
                let inside = "<a href=\"/a\">A</a><a href=\"/broken\">B</a><a href=\"/away\">C</a>";
                page(if q.header("cookie").contains("in=1") { inside } else { "<h1>Sign in</h1>" }).into()
            })
            .page("/a", page("<h1>A</h1>"))
            .page("/broken", Said::from("oh no").status(500))
            .page("/away", Said::from("").status(302).header("location", "https://127.0.0.1:1/"))
            .start()
            .await;
        let browser = site::browser().await;
        let inside = Walk { code: "document.cookie = 'in=1'", ..Walk::default() };
        assert_eq!(paths(&browser, &s.url, inside).await.unwrap(), ["/", "/a"]);
        assert_eq!(paths(&browser, &s.url, Walk::default()).await.unwrap(), ["/"]);
    });
}

#[test]
fn a_password_that_the_website_writes_into_its_own_html_is_not_passed_on() {
    site::run(async {
        let body = "<input class=\"pw\" type=\"password\" value=\"hunter2222\"><span onclick=\"go()\" class=\"show\"><input type=\"password\" value=\"hunter2222\"></span>";
        let s = site::site().page("/", page(body)).start().await;
        let r = look(&site::browser().await, &s.url, Walk::default()).await.unwrap();
        assert!(r.findings.iter().any(|f| f.find == "input.pw"), "{:?}", r.findings);
        assert!(!json!(r).to_string().contains("hunter2222"));
    });
}

#[test]
fn a_folder_is_enough() {
    site::run(async {
        let dir = Folder::new("scan");
        dir.write("index.html", &page("<button></button><a href=\"two\">Two</a>"));
        dir.write("two.html", &page_with("<a href=\"./\">One</a>", Look { title: "Two", ..Look::default() }));
        let browser = site::browser().await;
        let config = Config { folder: dir.at(""), ..Config::default() };
        let r = scan(&config, Quick { browser: Some(&browser), ..Quick::default() }).await.unwrap();
        assert_eq!(r.pages.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(), ["/", "/two"]);
        assert_eq!((r.controls, r.clear, r.findings[0].what.as_str()), (3, 2, "name"));
    });
}
