//! Small websites for the tests, one browser for all of them, and an AI that follows a script.
//! Used by the tests only: `mod site;`, and then
//!
//! ```ignore
//! #[test]
//! fn works() {
//!     site::run(async {
//!         let s = site::site().page("/", site::page("<h1>Shop</h1>")).on("POST /buy", |q| q.body.clone().into()).start().await;
//!         let p = site::browser().await.new_page(Open::default()).await.unwrap();
//!         ..
//!     })
//! }
//! ```
//!
//! Take `run` and not `#[tokio::test]`: all tests of a file share one browser, and it would end together with the first test.
#![allow(dead_code)]

use futures_util::future::BoxFuture;
use hyper::{HeaderMap, Response};
use pacenote::Result;
use pacenote::ai::{Ai, Answer, Question};
use pacenote::engine::{Browser, Engine, Launch, Open, Page};
use serde_json::{Value, json};
use std::ops::Deref;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;
use tokio::runtime::Runtime;
use tokio::sync::OnceCell;
use unsnag::patch::{Fix, build};
use unsnag::web::{Server, answer, read};

/// The browser that the tests use: Lightpanda, or Chrome with `TEST_BROWSER=chrome`
pub fn engine() -> Engine {
    std::env::var("TEST_BROWSER").ok().map_or(Engine::Lightpanda, |b| b.parse().expect("lightpanda or chrome"))
}

/// Runs a test. All tests of a file share what runs them, because they share the browser.
pub fn run<T>(test: impl Future<Output = T>) -> T {
    static ALL: LazyLock<Runtime> = LazyLock::new(|| Runtime::new().expect("a runtime"));
    ALL.block_on(test)
}

/// The browser that all tests of a file share. It ends when the program with the tests ends.
pub async fn browser() -> Browser {
    static ONE: OnceCell<Browser> = OnceCell::const_new();
    let start = || async { Browser::launch(Launch { browser: Some(engine()), ..Default::default() }).await.expect("a browser") };
    ONE.get_or_init(start).await.clone()
}

pub async fn wait(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

/// A whole page with this inside
pub fn page(body: &str) -> String {
    page_with(body, Look::default())
}

/// What a page has besides its content
#[derive(Clone, Copy, Debug)]
pub struct Look<'a> {
    pub title: &'a str,
    pub style: &'a str,
    pub script: &'a str,
}

impl Default for Look<'_> {
    fn default() -> Self {
        Look { title: "Test", style: "", script: "" }
    }
}

pub fn page_with(body: &str, Look { title, style, script }: Look) -> String {
    let script = if script.is_empty() { String::new() } else { format!("<script>{script}</script>") };
    format!(r#"<!doctype html><html lang="en"><head><title>{title}</title><style>{style}</style></head><body>{body}{script}</body></html>"#)
}

/// What a browser has asked
#[derive(Clone, Debug)]
pub struct Asked {
    pub method: String,
    /// path and query
    pub url: String,
    pub headers: HeaderMap,
    pub body: String,
}

impl Asked {
    /// A header, or an empty text
    pub fn header(&self, name: &str) -> String {
        self.headers.get(name).map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned()).unwrap_or_default()
    }
}

/// What the website answers. A text is a page: `"<p>Hello</p>".into()`
#[derive(Clone, Debug)]
pub struct Said {
    pub status: u16,
    pub kind: String,
    pub data: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

impl<T: Into<String>> From<T> for Said {
    fn from(text: T) -> Said {
        Said { status: 200, kind: "text/html; charset=utf-8".into(), data: text.into().into_bytes(), headers: Vec::new() }
    }
}

impl Said {
    pub fn status(mut self, status: u16) -> Said {
        self.status = status;
        self
    }
    /// Its content type
    pub fn kind(mut self, kind: &str) -> Said {
        self.kind = kind.into();
        self
    }
    pub fn header(mut self, name: &str, value: &str) -> Said {
        self.headers.push((name.into(), value.into()));
        self
    }
    /// Something else than text
    pub fn data(data: Vec<u8>, kind: &str) -> Said {
        Said { data, ..Said::from("").kind(kind) }
    }
}

type Reply = Arc<dyn Fn(&Asked) -> Said + Send + Sync>;

/// The pages of a website that is not running yet
#[derive(Clone, Default)]
pub struct Pages(Vec<(String, Reply)>);

/// A website without pages. Add some with `page` and `on`, then `start` it.
pub fn site() -> Pages {
    Pages::default()
}

impl Pages {
    /// A page that never changes. `path` is "/a", "/a?with=query", "POST /a", or "*" for everything else.
    pub fn page(self, path: &str, said: impl Into<Said>) -> Pages {
        let said = said.into();
        self.on(path, move |_| said.clone())
    }

    /// A page that looks at the question first
    pub fn on(mut self, path: &str, reply: impl Fn(&Asked) -> Said + Send + Sync + 'static) -> Pages {
        self.0.push((path.into(), Arc::new(reply)));
        self
    }

    fn answer(&self, q: &Asked) -> Said {
        let bare = q.url.split('?').next().unwrap_or_default();
        let find = |name: &str| self.0.iter().rev().find(|(path, _)| path == name);
        match find(&format!("{} {}", q.method, q.url)).or_else(|| find(&q.url)).or_else(|| find(bare)).or_else(|| find("*")) {
            Some((_, reply)) => reply(q),
            None => {
                Said::from(page_with("<h1>Nothing here</h1>", Look { title: "404", ..Default::default() })).status(404).kind("text/html")
            }
        }
    }

    pub async fn start(self) -> Site {
        let pages = Arc::new(self);
        let server = Server::start(Arc::new(move |q| {
            let pages = pages.clone();
            Box::pin(async move {
                let (method, url, headers) = (q.method().to_string(), q.uri().to_string(), q.headers().clone());
                let body = String::from_utf8_lossy(&read(q.into_body()).await.unwrap_or_default()).into_owned();
                let said = pages.answer(&Asked { method, url, headers, body });
                let mut a: Response<_> = answer(said.status, &said.kind, said.data);
                for (name, value) in &said.headers {
                    // Every letter is one byte, as in version 1.
                    let value: Vec<u8> = value.chars().map(|c| c as u8).collect();
                    let value = hyper::header::HeaderValue::from_bytes(&value).expect("a value");
                    a.headers_mut().append(name.parse::<hyper::header::HeaderName>().expect("a name"), value);
                }
                a
            })
        }))
        .await
        .expect("a free port");
        Site { url: server.url.clone(), server }
    }
}

/// Runs until it is closed or dropped.
pub struct Site {
    pub url: String,
    server: Server,
}

impl Site {
    pub fn close(&self) {
        self.server.close();
    }
}

/// Fixes from JSON: `fixes(json!([{ "find": ".add", "set": { "role": "button" } }]))`
pub fn fixes(list: Value) -> Vec<Fix> {
    serde_json::from_value(list).expect("a list of fixes")
}

/// A page with its own website, see `open`
pub struct Opened {
    pub page: Page,
    pub site: Site,
}

/// Opens some HTML with fixes in it, `json!([])` for none.
pub async fn open(html: &str, list: Value) -> Opened {
    open_at(html, list, "/", true).await
}

/// The same with another path. `plain`: read it like a machine, see `Open::plain`
pub async fn open_at(html: &str, list: Value, path: &str, plain: bool) -> Opened {
    let site = site().page("*", html).start().await;
    let list = fixes(list);
    let after = if list.is_empty() { Vec::new() } else { vec![build(&list, "")] };
    let page = browser().await.new_page(Open { plain, after, ..Default::default() }).await.expect("a tab");
    page.goto(&format!("{}{path}", site.url)).await.expect("the page");
    Opened { page, site }
}

impl Deref for Opened {
    type Target = Page;
    fn deref(&self) -> &Page {
        &self.page
    }
}

impl Opened {
    /// This attribute of all elements that the selector finds, `null` where there is none
    pub async fn attrs(&self, sel: &str, name: &str) -> Value {
        self.page
            .eval_with("(q, n) => [...document.querySelectorAll(q)].map((e) => e.getAttribute(n))", json!([sel, name]))
            .await
            .expect("the attributes")
    }

    /// What the fixes say about themselves: a list of `{fix, attr, now, why}`
    pub async fn report(&self) -> Vec<Value> {
        let all =
            self.page.eval("window.unsnag.check().map(({ fix, attr, now, why }) => ({ fix, attr, now, why }))").await.expect("a report");
        all.as_array().cloned().unwrap_or_default()
    }

    /// The runtime needs a moment to see what has changed.
    pub async fn wait(&self) {
        wait(60).await;
    }

    pub async fn close(self) {
        self.page.close().await;
        self.site.close();
    }
}

type Script = Box<dyn Fn(&Question) -> Result<Value> + Send + Sync>;

/// An AI that follows a script, see `scripted`
pub struct Scripted {
    model: String,
    reply: Script,
    seen: Mutex<Vec<Question>>,
}

/// An AI that follows a script: gets the question and returns `json!("text")`, or an object if JSON was asked for.
pub fn scripted(reply: impl Fn(&Question) -> Value + Send + Sync + 'static) -> Arc<Scripted> {
    named("scripted", reply)
}

/// The same with another name for the model
pub fn named(model: &str, reply: impl Fn(&Question) -> Value + Send + Sync + 'static) -> Arc<Scripted> {
    moody(model, move |q| Ok(reply(q)))
}

/// One that can also fail: `moody("scripted", |_| Err(Error::new("away")))`
pub fn moody(model: &str, reply: impl Fn(&Question) -> Result<Value> + Send + Sync + 'static) -> Arc<Scripted> {
    Arc::new(Scripted { model: model.into(), reply: Box::new(reply), seen: Mutex::default() })
}

impl Scripted {
    /// Everything it was asked so far
    pub fn seen(&self) -> Vec<Question> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl Ai for Scripted {
    fn model(&self) -> &str {
        &self.model
    }

    fn ask(&self, q: Question) -> BoxFuture<'_, Result<Answer>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner).push(q.clone());
        let (text, json) = match (self.reply)(&q) {
            Err(e) => return Box::pin(async move { Err(e) }),
            Ok(Value::String(text)) => (text, None),
            Ok(x) => (unsnag::json::text(&x), Some(x)),
        };
        let (input, output, cost, model) = (100, 10, 0.001, self.model.clone());
        Box::pin(async move { Ok(Answer { text, json, input, output, cost, ms: 1, model, ..Default::default() }) })
    }
}
