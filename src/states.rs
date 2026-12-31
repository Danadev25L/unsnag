//! Every page a visitor saw is kept as one frozen HTML file. Fixes are checked against these files:
//! fast, without the website, and always with the same result.

use crate::inside;
use crate::patch::{Fix, build, kind_of};
use crate::view::{path_of, usable};
use crate::visit::Keep;
use crate::web::{self, Handler, Server};
use futures_util::future::BoxFuture;
use futures_util::{StreamExt, TryStreamExt, stream};
use indexmap::IndexMap;
use pacenote::engine::{Browser, Open, Page};
use pacenote::{Result, Snap, js};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

/// A frozen page has no scripts. What listened to clicks before still counts as something to press.
const LISTEN: &str = "document.addEventListener('DOMContentLoaded', () => { for (const e of document.querySelectorAll('[data-un-click]')) e.addEventListener('click', () => {}); });";
/// Stops all movement on a page. Stands in place of the end of its head.
const CALM: &str =
    "<style>*,*::before,*::after{animation:none!important;transition:none!important;caret-color:transparent!important}</style></head>";
/// An empty picture. Where a picture is missing, a browser writes its `alt`, and on the real website nobody sees that.
const BLANK: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff!\xf9\x04\x01\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x01D\0;";
/// How many frozen pages are open at the same time
const SIDE_BY_SIDE: usize = 8;

/// What we have written into the HTML ourselves
static MARKS: LazyLock<Regex> = LazyLock::new(|| js::re(r#" data-un(-click)?="[^"]*""#, "g"));
/// Files that are not there any more
static FILE: LazyLock<Regex> = LazyLock::new(|| js::re(r"\.(png|jpe?g|gif|svg|webp|ico|css|js|woff2?)(\?|$)", "i"));

/// A control on a frozen page: its number, role, name and states
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Control {
    pub i: u32,
    pub r: String,
    pub n: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub s: Vec<String>,
}

/// One frozen page
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub id: String,
    /// such as /product/7?color=blue
    pub path: String,
    /// kind of page, such as /product/*
    pub kind: String,
    pub title: String,
    /// how many visitors were here
    pub seen: usize,
    pub html: String,
    pub controls: Vec<Control>,
}

/// All frozen pages, in the order in which they were seen. Visitors share it, so it takes `&self`.
#[derive(Default)]
pub struct States {
    all: Mutex<IndexMap<String, Arc<State>>>,
}

/// How frozen pages are opened
#[derive(Clone, Copy)]
pub struct Frozen<'a> {
    pub fixes: &'a [Fix],
    /// `page.index()` reads them the way an AI agent sees them
    pub plain: bool,
    /// scripts that run before everything else
    pub before: &'a [String],
    /// stops all movement on the page
    pub calm: bool,
}

impl Default for Frozen<'_> {
    fn default() -> Self {
        Frozen { fixes: &[], plain: true, before: &[], calm: false }
    }
}

impl States {
    pub fn new() -> States {
        States::default()
    }

    fn lock(&self) -> MutexGuard<'_, IndexMap<String, Arc<State>>> {
        self.all.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// All of them, in the order in which they were seen
    pub fn all(&self) -> Vec<Arc<State>> {
        self.lock().values().cloned().collect()
    }

    pub fn len(&self) -> usize {
        self.lock().len()
    }

    pub fn is_empty(&self) -> bool {
        self.lock().is_empty()
    }

    pub fn get(&self, id: &str) -> Option<Arc<State>> {
        self.lock().get(id).cloned()
    }

    /// Keeps the page as it is now and returns its id, or an empty text if that does not work. The same page is only kept once.
    /// `snap`: what the visitor was shown. `tried`: it was not a visitor who got here, but the prober.
    pub async fn take(&self, page: &Page, snap: &Snap, tried: bool) -> String {
        let all = usable(snap);
        let numbers: Vec<u32> = all.iter().map(|n| n.i).collect();
        let Ok(Value::String(html)) = page.eval_with(inside::FREEZE, json!([numbers])).await else { return String::new() };
        if html.is_empty() {
            return html;
        }
        let path = path_of(&snap.url);
        let kind = kind_of(&path);
        let id = id_of(&kind, &html);
        let mut states = self.lock();
        let state = states.entry(id.clone()).or_insert_with(|| {
            let controls = all.iter().map(|n| Control { i: n.i, r: n.r.clone(), n: n.n.clone(), s: n.s.clone() }).collect();
            Arc::new(State { id: id.clone(), path, kind, title: snap.title.clone(), seen: 0, html, controls })
        });
        if !tried {
            Arc::make_mut(state).seen += 1;
        }
        id
    }

    /// Opens frozen pages again, at most 8 side by side, and does something with each. The results are in the order of the pages.
    ///
    /// ```ignore
    /// let lines = States::open(&browser, &pages, |p, _| async move { p.eval_with(inside::LINES, json!([])).await }, Frozen::default()).await?;
    /// ```
    pub async fn open<T, F, Fut>(browser: &Browser, states: &[Arc<State>], job: F, o: Frozen<'_>) -> Result<Vec<T>>
    where
        F: Fn(Page, Arc<State>) -> Fut + Send + Sync,
        Fut: Future<Output = Result<T>> + Send,
        T: Send,
    {
        let files: Files = Arc::default();
        let server = Server::start(answers(files.clone())).await?;
        let mut after = vec![LISTEN.to_string()];
        if !o.fixes.is_empty() {
            after.push(build(o.fixes, ""));
        }
        let how = Open { plain: o.plain, before: o.before.to_vec(), after, ..Open::default() };
        let jobs = states.iter().cloned().enumerate().map(|(k, s)| {
            // Every page needs an address of its own, so that they do not mix.
            let host = format!("s{k}.localhost:{}", server.port);
            let (files, how, job) = (&files, &how, &job);
            async move {
                let html = if o.calm { s.html.replacen("</head>", CALM, 1) } else { s.html.clone() };
                lock(files).insert(host.clone(), html);
                let page = browser.new_page(how.clone()).await?;
                let r = match page.goto(&format!("http://{host}{}", s.path)).await {
                    Ok(_) => job(page.clone(), s).await,
                    Err(e) => Err(e),
                };
                page.close().await;
                lock(files).remove(&host);
                r.map(|r| (k, r))
            }
        });
        let mut out: Vec<(usize, T)> = stream::iter(jobs).buffer_unordered(SIDE_BY_SIDE).try_collect().await?;
        out.sort_by_key(|(k, _)| *k);
        Ok(out.into_iter().map(|(_, r)| r).collect())
    }

    /// The HTML of frozen pages, shortened for an AI to `max` signs. `care`: what matters most, a list of numbers of controls and of selectors.
    pub async fn trimmed(
        browser: &Browser,
        states: &[Arc<State>],
        max: usize,
        care: impl Fn(&State) -> Vec<Value> + Send + Sync,
    ) -> Result<Vec<String>> {
        let job = |p: Page, s: Arc<State>| {
            let args = json!([max, care(&s)]);
            async move { Ok(serde_json::from_value(p.eval_with(inside::TRIM, args).await?)?) }
        };
        States::open(browser, states, job, Frozen::default()).await
    }
}

/// The same page always has the same id, whatever numbers we have written into it.
fn id_of(kind: &str, html: &str) -> String {
    let sum = Sha256::new().chain_update(kind).chain_update(MARKS.replace_all(html, "").as_bytes()).finalize();
    sum.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// Host -> HTML of the frozen page that lives there
type Files = Arc<Mutex<HashMap<String, String>>>;

fn lock(files: &Files) -> MutexGuard<'_, HashMap<String, String>> {
    files.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A frozen page answers under its own path. Pictures are empty, everything else is not there any more.
fn answers(files: Files) -> Handler {
    Arc::new(move |q| {
        let head = |name: &str| q.headers().get(name).and_then(|v| v.to_str().ok()).unwrap_or_default();
        let accept = head("accept");
        let asks = (accept.is_empty() || accept == "*/*" || accept.contains("text/html")) && !FILE.is_match(&q.uri().to_string());
        let html = lock(&files).get(head("host")).filter(|_| asks).cloned();
        let a = match html {
            _ if accept.starts_with("image/") => web::answer(200, "image/gif", BLANK),
            Some(html) => web::answer(200, "text/html; charset=utf-8", html),
            None => web::answer(404, "text/plain", ""),
        };
        Box::pin(async move { a })
    })
}

impl Keep for States {
    fn take<'a>(&'a self, page: &'a Page, snap: &'a Snap) -> BoxFuture<'a, String> {
        Box::pin(States::take(self, page, snap, false))
    }
}
