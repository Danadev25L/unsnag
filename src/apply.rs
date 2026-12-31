//! Writes the fixes into the HTML files of a website, so that it needs no extra script.
//! That works for everything that is always true. What has to follow the page, such as "switched on",
//! stays with unsnag.js.
//!
//! A browser finds out which tag gets which name. It is written into exactly this tag, and not
//! one other character of the file is changed.

use crate::app::side_by_side;
use crate::patch::{Fix, STATES, build, fits};
use crate::path;
use crate::r#static::kind;
use crate::web::{Body, Server, answer};
use hyper::Response;
use pacenote::engine::{Browser, Open};
use pacenote::{Result, js};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use url::Url;

const MARK: &str = "data-un-at";
/// What stands in here is text, even if it looks like a tag.
const RAW: [&str; 8] = ["script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes"];
/// Reads in the page which mark gets which name, and by which fix.
const FOUND: &str = "(mark) => {
  const got = window.unsnag.list();
  const by = new Map(window.unsnag.check().filter((c) => c.el && !c.why).map((c) => [`${c.el.getAttribute(mark)} ${c.attr}`, c.fix]));
  return got.map(({ el, attr, was, now }) => ({ at: el.getAttribute(mark), attr, was, now, fix: by.get(`${el.getAttribute(mark)} ${attr}`) }));
}";

/// What a page needs to look right. Scripts are not among it.
static LOOKS: LazyLock<Regex> = LazyLock::new(|| js::re(r"\.(css|svg|png|jpe?g|gif|webp|avif|woff2?|ttf)$", "i"));
static HTML: LazyLock<Regex> = LazyLock::new(|| js::re(r"\.html?$", "i"));
static INDEX: LazyLock<Regex> = LazyLock::new(|| js::re(r"\/index\.html?$", "i"));

/// One attribute in one tag
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Change {
    /// where the tag begins
    pub at: usize,
    pub line: usize,
    pub tag: String,
    pub attr: String,
    pub was: Option<String>,
    pub now: String,
}

/// A file that gets other text
#[derive(Clone, Debug, PartialEq)]
pub struct Edited {
    pub file: String,
    pub text: String,
    pub changes: Vec<Change>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Applied {
    pub files: Vec<Edited>,
    /// files that could not be read
    pub odd: Vec<String>,
    /// fixes that need unsnag.js
    pub left: Vec<Fix>,
    /// fixes that fit nothing in these files
    pub unused: Vec<Fix>,
}

/// A start tag of an HTML file, with its places in the text
#[derive(Clone, Debug, PartialEq)]
pub struct Tag {
    pub name: String,
    pub from: usize,
    /// behind the name
    pub after: usize,
    /// where a new attribute can be put
    pub end: usize,
    pub attrs: Vec<Attr>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Attr {
    pub name: String,
    pub from: usize,
    pub to: usize,
}

/// All start tags of an HTML file
pub fn tags(html: &str) -> Vec<Tag> {
    static OPEN: LazyLock<Regex> = LazyLock::new(|| js::re(r"<!--[\s\S]*?(?:-->|$)|<[!?\/][^>]*>|<([a-z][^\s\/>]*)", "i"));
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(m) = OPEN.captures_at(html, at) {
        at = m.get(0).map_or(html.len(), |all| all.end());
        let Some(name) = m.get(1) else { continue };
        let (attrs, end) = attributes(html, at);
        let tag = Tag { name: name.as_str().to_lowercase(), from: name.start() - 1, after: at, end, attrs };
        at = html[end..].find('>').map_or(html.len(), |close| end + close + 1);
        if RAW.contains(&tag.name.as_str()) {
            at = closing(html, at, &tag.name);
        }
        out.push(tag);
    }
    out
}

/// The attributes that begin here, and the end of the last one
fn attributes(html: &str, from: usize) -> (Vec<Attr>, usize) {
    static ATTR: LazyLock<Regex> = LazyLock::new(|| js::re(r#"^[\s\/]*([^\s\/>][^\s\/>=]*)(?:\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+))?"#, ""));
    let (mut all, mut end) = (Vec::new(), from);
    while let Some(m) = ATTR.captures(&html[end..]) {
        let to = end + m.get(0).map_or(0, |all| all.end());
        if let Some(name) = m.get(1) {
            all.push(Attr { name: name.as_str().to_lowercase(), from: end + name.start(), to });
        }
        end = to;
    }
    (all, end)
}

/// Where the element with this name ends, or else the end of the file
fn closing(html: &str, from: usize, name: &str) -> usize {
    let ends = |rest: &str| rest.starts_with(|c| c == '/' || c == '>' || js::is_space(c));
    let fits = |at: &usize| {
        let begin = at + 2;
        html.get(begin..begin + name.len()).is_some_and(|n| n.eq_ignore_ascii_case(name)) && ends(&html[begin + name.len()..])
    };
    html[from..].match_indices("</").map(|(i, _)| from + i).find(fits).unwrap_or(html.len())
}

fn escaped(s: &str) -> String {
    s.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;")
}

/// An attribute for the tag that begins at `at`
#[derive(Clone, Copy, Debug)]
pub struct Put<'a> {
    pub at: usize,
    pub attr: &'a str,
    pub now: &'a str,
}

/// Puts attributes into tags.
pub fn put(html: &str, changes: &[Put]) -> String {
    let all: HashMap<usize, Tag> = tags(html).into_iter().map(|tag| (tag.from, tag)).collect();
    let edit = |Put { at, attr, now }: &Put| {
        let tag = all.get(at)?;
        let text = format!(r#"{attr}="{}""#, escaped(now));
        Some(match tag.attrs.iter().find(|a| a.name == *attr) {
            Some(old) => (old.from, old.to, text),
            None => (tag.end, tag.end, format!(" {text}")),
        })
    };
    let mut edits: Vec<_> = changes.iter().filter_map(edit).collect();
    // Several for one tag keep their order.
    edits.sort_by_key(|(from, ..)| *from);
    let (mut out, mut at) = (String::with_capacity(html.len()), 0);
    for (from, to, text) in edits {
        out += html.get(at..from).unwrap_or_default();
        out += &text;
        at = to;
    }
    out + &html[at..]
}

/// Can it be written down once and for all?
pub fn lasting(fix: &Fix) -> bool {
    static FOLLOWS: LazyLock<Regex> = LazyLock::new(|| js::re(r"\{(is|has|shown|value):", ""));
    !fix.set.iter().any(|(attr, value)| STATES.contains(&attr.as_str()) || attr.starts_with("aria-value") || FOLLOWS.is_match(value))
}

/// All HTML files in a folder
async fn find(folder: &Path) -> Result<Vec<PathBuf>> {
    let (mut out, mut open) = (Vec::new(), vec![folder.to_path_buf()]);
    while let Some(folder) = open.pop() {
        let mut list = tokio::fs::read_dir(&folder).await?;
        while let Some(e) = list.next_entry().await? {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "node_modules" {
                continue;
            }
            if e.file_type().await?.is_dir() {
                open.push(e.path());
            } else if HTML.is_match(&name) {
                out.push(e.path());
            }
        }
    }
    out.sort_by_cached_key(|path| path.to_string_lossy().encode_utf16().collect::<Vec<_>>());
    Ok(out)
}

/// about.html is also /about, and index.html is the folder itself.
fn paths(file: &str) -> Vec<String> {
    let whole = format!("/{}", file.replace(std::path::MAIN_SEPARATOR, "/"));
    let mut all = vec![whole.clone(), HTML.replace(&whole, "").into_owned()];
    if INDEX.is_match(&whole) {
        all.push(INDEX.replace(&whole, "/").into_owned());
    }
    all
}

/// The marked pages by their path
type Pages = Arc<Mutex<HashMap<String, String>>>;

/// Answers with a marked page, or with something that a page needs to look right.
async fn show(folder: &Path, pages: &Pages, asked: &str) -> Response<Body> {
    let gone = || answer(404, "text/plain", "");
    let Some(url) = Url::parse("http://x").ok().and_then(|base| base.join(asked).ok()) else { return gone() };
    // A name such as "100%.png" stays as it is.
    let at = js::decode_part(url.path()).unwrap_or_else(|| url.path().to_string());
    let page = pages.lock().unwrap_or_else(PoisonError::into_inner).get(&at).cloned();
    if let Some(page) = page {
        return answer(200, "text/html; charset=utf-8", page);
    }
    let file = path::join(folder, &at);
    // Only from this folder.
    if !LOOKS.is_match(&file.to_string_lossy()) || path::relative(folder, &file).starts_with("..") {
        return gone();
    }
    match tokio::fs::read(&file).await {
        Ok(data) => answer(200, kind(&path::ending(&file)).unwrap_or("application/octet-stream"), data),
        Err(_) => gone(),
    }
}

/// What the browser has found out about one attribute
#[derive(Deserialize)]
struct Found {
    /// the mark of the tag. What the browser has added by itself, such as `<tbody>`, is not in the file and has none
    at: Option<String>,
    attr: String,
    was: Option<String>,
    now: String,
    fix: Option<usize>,
}

enum Did {
    Nothing,
    /// it could not be read
    Odd(String),
    /// the new text, and the numbers of the fixes that are in it now
    Edited(Edited, Vec<usize>),
}

struct Work<'a> {
    folder: &'a Path,
    fixes: &'a [Fix],
    browser: &'a Browser,
    pages: Pages,
    site: &'a str,
    write: bool,
}

/// `folder`: with the HTML files of the website. Without `write` nothing is changed.
pub async fn apply(folder: &Path, fixes: &[Fix], browser: &Browser, write: bool) -> Result<Applied> {
    let folder = path::resolve("", folder);
    let (now, left): (Vec<Fix>, Vec<Fix>) = fixes.iter().cloned().partition(lasting);
    let files = find(&folder).await?;
    let pages = Pages::default();
    let (at, shown) = (folder.clone(), pages.clone());
    let server = Server::start(Arc::new(move |q| {
        let (at, shown) = (at.clone(), shown.clone());
        Box::pin(async move { show(&at, &shown, &q.uri().to_string()).await })
    }))
    .await?;
    let work = Work { folder: &folder, fixes: &now, browser, pages, site: &server.url, write };
    let done = side_by_side(files.iter().map(|file| work.one(file)), 4).await?;
    let mut all = Applied { left, ..Default::default() };
    let mut used = HashSet::new();
    for did in done {
        match did {
            Did::Nothing => {}
            Did::Odd(name) => all.odd.push(name),
            Did::Edited(file, fixes) => {
                used.extend(fixes);
                all.files.push(file);
            }
        }
    }
    all.unused = now.into_iter().enumerate().filter(|(i, _)| !used.contains(i)).map(|(_, fix)| fix).collect();
    Ok(all)
}

impl Work<'_> {
    async fn one(&self, file: &Path) -> Result<Did> {
        let name = path::relative(self.folder, file).to_string_lossy().into_owned();
        let Some(html) = tokio::fs::read(file).await.ok().and_then(|data| String::from_utf8(data).ok()) else { return Ok(Did::Odd(name)) };
        let paths = paths(&name);
        let mine: Vec<usize> = (0..self.fixes.len()).filter(|i| paths.iter().any(|p| fits(self.fixes[*i].on(), p))).collect();
        if mine.is_empty() {
            return Ok(Did::Nothing);
        }
        let all = tags(&html);
        let mut found = self.look(&paths[0], marked(&html, &all), &mine).await?;
        found.sort_by_key(|(at, _)| *at);
        if found.is_empty() {
            return Ok(Did::Nothing);
        }
        let changes: Vec<_> = found.iter().map(|(at, c)| Put { at: *at, attr: &c.attr, now: &c.now }).collect();
        let text = put(&html, &changes);
        if self.write {
            tokio::fs::write(file, &text).await?;
        }
        let used = found.iter().filter_map(|(_, c)| c.fix.and_then(|i| mine.get(i).copied())).collect();
        let ends: HashMap<usize, usize> = all.iter().map(|tag| (tag.from, tag.end)).collect();
        let changes = found.into_iter().map(|(at, c)| {
            let (before, end) = (&html[..at], ends.get(&at).copied().unwrap_or(at));
            let tag = format!("{}>", js::slice(&js::narrow(&html[at..end]), 0, 120));
            Change { at: js::len(before), line: before.matches('\n').count() + 1, tag, attr: c.attr, was: c.was, now: c.now }
        });
        Ok(Did::Edited(Edited { file: name, text, changes: changes.collect() }, used))
    }

    /// Opens the marked page and asks the fixes what they do there: where a tag begins, and what it gets.
    async fn look(&self, at: &str, marked: String, mine: &[usize]) -> Result<Vec<(usize, Found)>> {
        self.pages.lock().unwrap_or_else(PoisonError::into_inner).insert(at.to_string(), marked);
        let fixes: Vec<_> = mine.iter().map(|i| Fix { page: None, why: String::new(), ..self.fixes[*i].clone() }).collect();
        let page = self.browser.new_page(Open { after: vec![build(&fixes, "")], ..Default::default() }).await?;
        let url = format!("{}{}", self.site, js::encode_uri(at).replace('#', "%23").replace('?', "%3F"));
        let found = async {
            page.goto(&url).await?;
            page.eval_with(FOUND, json!([MARK])).await
        };
        let found = found.await;
        page.close().await;
        let found: Vec<Found> = serde_json::from_value(found?)?;
        Ok(found.into_iter().filter_map(|c| Some((c.at.as_ref()?.parse().ok()?, c))).collect())
    }
}

/// Every tag gets its place as a mark. A second "type" does not count, so no script runs.
fn marked(html: &str, all: &[Tag]) -> String {
    let (mut out, mut at) = (String::with_capacity(html.len() * 2), 0);
    for tag in all {
        out += &html[at..tag.after];
        out += &format!(r#" {MARK}="{}"{}"#, tag.from, if tag.name == "script" { r#" type="un/off""# } else { "" });
        at = tag.after;
    }
    out + &html[at..]
}
