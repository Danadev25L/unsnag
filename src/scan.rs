//! A first look, without any AI: goes through the website and lists what an AI agent cannot
//! make sense of. It costs nothing, takes seconds and changes nothing, since it only reads.

use crate::app::{App, enter};
use crate::config::Config;
use crate::patch::{Fix, build, kind_of};
use crate::view::{Thing, path_of, things};
use futures_util::future::join_all;
use indexmap::IndexMap;
use pacenote::engine::{Browser, Launch, Open, Page, Say};
use pacenote::{Error, Result, js};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::sync::LazyLock;
use tokio_util::sync::CancellationToken;
use url::Url;

/// What can be unclear about something one can use, in words for people. The worst first.
pub const UNCLEAR: [(&str, &str); 7] = [
    ("role", "can be clicked, but nothing says so"),
    ("write", "can be written in, but nothing says so"),
    ("name", "has no name"),
    ("field", "a field, but it does not say for what"),
    ("mouse", "only shows up under the mouse"),
    ("state", "is switched on or chosen, but only its look says so"),
    ("sign", "is only called by a sign"),
];

/// How to walk through a website
#[derive(Clone)]
pub struct Walk<'a> {
    /// paths to begin at
    pub start: Vec<String>,
    /// how many pages at most
    pub max: usize,
    /// how many of one kind
    pub twins: usize,
    /// runs before every page, for example to log in
    pub code: &'a str,
    pub fixes: &'a [Fix],
    /// `page.index()` reads the way an AI agent sees it
    pub plain: bool,
    pub parallel: usize,
    pub signal: Option<CancellationToken>,
}

impl Default for Walk<'_> {
    fn default() -> Self {
        Walk { start: vec!["/".into()], max: 12, twins: 2, code: "", fixes: &[], plain: true, parallel: 6, signal: None }
    }
}

/// Where the walk is right now
#[derive(Clone, Debug, Default, PartialEq)]
pub struct At {
    pub path: String,
    /// kind of page, such as /product/*
    pub kind: String,
    pub title: String,
}

/// A page and what came out there
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seen<T> {
    pub path: String,
    pub kind: String,
    pub title: String,
    pub out: T,
}

/// Addresses that are files, or that do something as soon as they are opened
static LEAVE: LazyLock<Regex> = LazyLock::new(|| {
    let files = r"\.(pdf|zip|gz|dmg|exe|msi|png|jpe?g|gif|svg|webp|ico|mp[34]|webm|csv|xlsx?|docx?|pptx?|xml|json|rss|atom|ics|txt)$";
    let acts =
        r"(^|[/._=-])(log-?out|sign-?out|abmelden|delete|remove|destroy|unsubscribe|add|buy|checkout|download|export|print)([/._=&-]|$)";
    js::re(&format!("{files}|{acts}"), "i")
});
/// The last part of a path
static LAST: LazyLock<Regex> = LazyLock::new(|| js::re(r"[^/]+\/?$", ""));

const LINKS: &str = "[...document.querySelectorAll('a[href]')].map((a) => a.href)";

/// The page an address stands for. What is behind a # is only a page of its own if it looks like a path.
fn page(u: &Url) -> String {
    let query = u.query().filter(|q| !q.is_empty()).map_or_else(String::new, |q| format!("?{q}"));
    let hash = u.fragment().filter(|h| h.starts_with('/') || h.starts_with("!/")).map_or_else(String::new, |h| format!("#{h}"));
    format!("{}{query}{hash}", u.path())
}

/// Which pages come next, and which kinds were seen often enough
struct Queue {
    /// the website
    home: Url,
    next: VecDeque<String>,
    seen: HashSet<String>,
    often: HashMap<String, usize>,
    twins: usize,
}

impl Queue {
    fn add(&mut self, url: &str) {
        let Ok(u) = self.home.join(url) else { return };
        let query = u.query().filter(|q| !q.is_empty()).map_or_else(String::new, |q| format!("?{q}"));
        if u.origin() != self.home.origin() || LEAVE.is_match(&format!("{}{query}", u.path())) {
            return;
        }
        let at = page(&u);
        if self.seen.insert(at.clone()) {
            self.next.push_back(at);
        }
    }

    /// Numbers are the same kind of page, and so are, after a few of them, all pages in one folder.
    fn room(&mut self, at: &str) -> bool {
        let kind = kind_of(at);
        let folder = LAST.replace(&kind, "").into_owned();
        let some = if js::len(&folder) > 1 { format!("{folder} {}", kind.split('/').count()) } else { String::new() };
        let often = |k: &str| self.often.get(k).copied().unwrap_or_default();
        if often(&kind) >= self.twins || (!some.is_empty() && often(&some) > self.twins) {
            return false;
        }
        for k in [kind, some].into_iter().filter(|k| !k.is_empty()) {
            *self.often.entry(k).or_default() += 1;
        }
        true
    }

    /// The next pages to look at, `n` at most
    fn take(&mut self, n: usize) -> Vec<String> {
        let mut out = Vec::new();
        while out.len() < n
            && let Some(at) = self.next.pop_front()
        {
            if self.room(&at) {
                out.push(at);
            }
        }
        out
    }
}

/// Walks through a website, link by link, and looks at every kind of page once or twice.
pub async fn crawl<T, F, Fut>(browser: &Browser, site: &str, job: F, o: Walk<'_>) -> Result<Vec<Seen<T>>>
where
    F: Fn(Page, At) -> Fut + Send + Sync,
    Fut: Future<Output = Result<T>> + Send,
    T: Send,
{
    let home = Url::parse(site)?.join("/")?;
    let origin = home.origin().ascii_serialization();
    let mut queue = Queue { home, next: VecDeque::new(), seen: HashSet::new(), often: HashMap::new(), twins: o.twins };
    for s in &o.start {
        queue.add(s);
    }
    let after = if o.fixes.is_empty() { Vec::new() } else { vec![build(o.fixes, "")] };
    let how = Open { plain: o.plain, after, ..Open::default() };
    let walk = Step { browser, site, code: o.code, how, job: &job };
    let mut out: Vec<Seen<T>> = Vec::new();
    while !queue.next.is_empty() && out.len() < o.max {
        if o.signal.as_ref().is_some_and(CancellationToken::is_cancelled) {
            return Err(Error::new("stopped"));
        }
        let now = queue.take(o.parallel.min(o.max - out.len()));
        let got = join_all(now.iter().map(|at| walk.one(format!("{origin}{at}")))).await;
        if out.is_empty() && !got.is_empty() && !got.iter().any(|g| matches!(g, Ok(Some(_)))) {
            let why = got.into_iter().find_map(Result::err);
            return Err(why.unwrap_or_else(|| Error::new(format!("{origin}{} cannot be opened.", now[0]))));
        }
        for (seen, links) in got.into_iter().flatten().flatten() {
            if out.iter().any(|o| o.path == seen.path) {
                continue;
            }
            for l in &links {
                queue.add(l);
            }
            out.push(seen);
        }
    }
    Ok(out)
}

/// What is needed for looking at one page
struct Step<'a, F> {
    browser: &'a Browser,
    site: &'a str,
    code: &'a str,
    how: Open,
    job: &'a F,
}

impl<F> Step<'_, F> {
    /// The page and its links. Nothing if there is no such page, or if it leads away.
    async fn one<T, Fut>(&self, url: String) -> Result<Option<(Seen<T>, Vec<String>)>>
    where
        F: Fn(Page, At) -> Fut + Send + Sync,
        Fut: Future<Output = Result<T>> + Send,
        T: Send,
    {
        let p = self.browser.new_page(self.how.clone()).await?;
        let r = self.look(&p, &url).await;
        p.close().await;
        r
    }

    async fn look<T, Fut>(&self, p: &Page, url: &str) -> Result<Option<(Seen<T>, Vec<String>)>>
    where
        F: Fn(Page, At) -> Fut + Send + Sync,
        Fut: Future<Output = Result<T>> + Send,
        T: Send,
    {
        enter(p, self.site, self.code).await?;
        let at = p.goto(url).await?;
        let here = Url::parse(&at.url)?;
        if at.status.is_some_and(|s| s >= 400) || here.origin() != Url::parse(url)?.origin() {
            return Ok(None);
        }
        let links = p.eval(LINKS).await.unwrap_or_default();
        let links = links.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect();
        let path = page(&here);
        let kind = kind_of(&path);
        let out = (self.job)(p.clone(), At { path: path.clone(), kind: kind.clone(), title: at.title.clone() }).await?;
        Ok(Some((Seen { path, kind, title: at.title, out }, links)))
    }
}

/// Is there anything in it that can be read out?
static SAYS: LazyLock<Regex> = LazyLock::new(|| js::re(r"[\p{L}\p{N}]", "u"));
/// What one fills in or ticks
const FIELDS: [&str; 14] = [
    "textbox",
    "searchbox",
    "password",
    "combobox",
    "listbox",
    "spinbutton",
    "slider",
    "date",
    "time",
    "file",
    "color",
    "checkbox",
    "radio",
    "switch",
];

/// What is unclear about one control.
fn unclear(c: &Thing) -> Vec<&'static str> {
    let mut out = Vec::new();
    if c.role == "clickable" {
        out.push("role");
    } else if c.bare {
        out.push("write");
    } else if c.name.is_empty() {
        out.push(if FIELDS.contains(&&*c.role) { "field" } else { "name" });
    } else if !SAYS.is_match(&c.name) {
        out.push("sign");
    }
    if !c.by.is_empty() {
        out.push("mouse");
    }
    if !c.mark.is_empty() {
        out.push("state");
    }
    out
}

static TAG: LazyLock<Regex> = LazyLock::new(|| js::re(r"^<([\w-]+)[^>]*>?", ""));
static CLASS: LazyLock<Regex> = LazyLock::new(|| js::re(r#" class="([^"]+)""#, ""));
/// Other attributes that say something about an element: name and value
static ATTRIBUTE: LazyLock<fancy_regex::Regex> =
    LazyLock::new(|| js::fancy(r#" ((?:id|name|type|href|title|data-(?!un-)[\w-]+)="(?!\d*")([^"]+)")"#, ""));

/// The selector people would write: the classes of the element, another attribute that says something, or how it stands in the page.
fn short(c: &Thing) -> String {
    let (open, tag) =
        TAG.captures(&c.html).map_or(("", ""), |m| (m.get(0).map_or("", |m| m.as_str()), m.get(1).map_or("", |m| m.as_str())));
    let class = CLASS.captures(open).map(|m| m[1].to_string()).unwrap_or_default();
    let classes: String = class.split(js::is_space).filter(|x| !x.is_empty() && *x != c.mark).take(2).map(|x| format!(".{x}")).collect();
    if !classes.is_empty() {
        return format!("{tag}{classes}");
    }
    let attribute = ATTRIBUTE.captures_iter(open).flatten().find(|m| js::len(&m[2]) <= 30);
    if let Some(m) = attribute {
        return format!("{tag}[{}]", &m[1]);
    }
    let steps: Vec<&str> = c.css.split(" > ").collect();
    steps[steps.len().saturating_sub(2)..].join(" > ")
}

/// One kind of thing that is not clear
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Finding {
    /// one of `UNCLEAR`
    pub what: String,
    /// how many of them
    pub count: usize,
    /// kinds of pages it is on
    pub pages: Vec<String>,
    /// what it is, as a selector
    pub find: String,
    /// what it is called, if it is called anything
    pub name: String,
    /// one of them
    pub html: String,
    /// where this one is
    pub path: String,
    /// the class that says it is on
    pub mark: String,
}

/// One page in numbers
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Looked {
    pub path: String,
    pub title: String,
    pub controls: usize,
    pub clear: usize,
}

/// What a first look has found
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scan {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub site: String,
    pub pages: Vec<Looked>,
    pub findings: Vec<Finding>,
    /// how many things to use there are
    pub controls: usize,
    /// how many of them say what they are
    pub clear: usize,
}

/// A look at a site that is running already.
pub async fn look(browser: &Browser, site: &str, o: Walk<'_>) -> Result<Scan> {
    let pages = crawl(browser, site, |p, _| async move { things(&p).await }, o).await?;
    Ok(Scan { site: site.into(), ..tally(&pages) })
}

/// Counts what is unclear. `site` stays empty.
pub fn tally(pages: &[Seen<Vec<Thing>>]) -> Scan {
    let mut all: IndexMap<String, Finding> = IndexMap::new();
    let mut r = Scan::default();
    for p in pages {
        let mut clear = 0;
        for c in &p.out {
            let what = unclear(c);
            clear += usize::from(what.is_empty());
            for w in what {
                let key = format!("{w} {} {}", c.kind, if w == "sign" { &*c.name } else { "" });
                let f = all.entry(key).or_insert_with(|| Finding {
                    what: w.into(),
                    find: short(c),
                    name: c.name.clone(),
                    html: c.html.clone(),
                    path: p.path.clone(),
                    mark: if w == "state" { c.mark.clone() } else { String::new() },
                    ..Finding::default()
                });
                f.count += 1;
                if !f.pages.contains(&p.kind) {
                    f.pages.push(p.kind.clone());
                }
            }
        }
        r.controls += p.out.len();
        r.clear += clear;
        r.pages.push(Looked { path: p.path.clone(), title: p.title.clone(), controls: p.out.len(), clear });
    }
    r.findings = all.into_values().collect();
    r.findings.sort_by_key(|f| (UNCLEAR.iter().position(|(what, _)| *what == f.what), Reverse(f.count)));
    r
}

/// Settings of `scan`
#[derive(Clone)]
pub struct Quick<'a> {
    /// one that is running already, or else one is started
    pub browser: Option<&'a Browser>,
    pub fixes: &'a [Fix],
    /// how many pages at most
    pub pages: usize,
    pub signal: Option<CancellationToken>,
    /// gets what the browser has to say, such as that it is being downloaded
    pub say: Option<Say>,
}

impl Default for Quick<'_> {
    fn default() -> Self {
        Quick { browser: None, fixes: &[], pages: 12, signal: None, say: None }
    }
}

/// The same with everything it needs: starts the site if there is a command for it, and a browser. An address is enough.
pub async fn scan(config: &Config, o: Quick<'_>) -> Result<Scan> {
    let own = match o.browser {
        Some(_) => None,
        None => Some(Browser::launch(Launch { browser: config.browser, say: o.say.clone(), ..Launch::default() }).await?),
    };
    let app = App::new(Config { keep: true, reset: String::new(), ..config.clone() });
    let r = match o.browser.or(own.as_ref()) {
        Some(browser) => begin(&app, browser, &o).await,
        None => Err(Error::new("There is no browser")),
    };
    app.close().await;
    if let Some(own) = own {
        own.close().await;
    }
    r
}

async fn begin(app: &App, browser: &Browser, o: &Quick<'_>) -> Result<Scan> {
    // An address with a path is where people come in.
    let first = if app.config.site.is_empty() { "/".into() } else { path_of(&app.config.site) };
    let mut start = vec![first];
    for t in &app.config.tasks {
        let at = if t.start.is_empty() { "/" } else { &t.start };
        if !start.iter().any(|s| s == at) {
            start.push(at.into());
        }
    }
    let copy = app.take().await?;
    let r = look(
        browser,
        &copy.url,
        Walk { start, max: o.pages, code: &app.config.enter, fixes: o.fixes, signal: o.signal.clone(), ..Walk::default() },
    )
    .await;
    copy.stop().await;
    r
}
