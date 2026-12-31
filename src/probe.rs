//! What does this button do? Nobody has to guess: every unclear control is pressed in a throw-away
//! copy of the site, and what changes is written down. A name that is based on that is a true name.

use crate::app::{App, enter, realm};
use crate::inside;
use crate::states::{Frozen, State, States};
use crate::view::{Thing, cut, path, path_of, things, usable};
use crate::visit::Visit;
use futures_util::{StreamExt, TryStreamExt, stream};
use indexmap::IndexMap;
use pacenote::engine::{Browser, Open, Page};
use pacenote::guard::{Allow, Guard, Rules};
use pacenote::session::{self, Session};
use pacenote::trail::Act;
use pacenote::{Cmd, Kind, Node, Result, Snap, Verb, js};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use url::{Position, Url};

/// What is only filled in, and never pressed
const FIELDS: [&str; 11] =
    ["textbox", "searchbox", "password", "combobox", "listbox", "spinbutton", "slider", "date", "time", "file", "color"];

/// What came of pressing one control
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Proof {
    /// everything that looks like it on this kind of page has the same key
    pub key: String,
    /// kind of page, such as /product/*
    pub page: String,
    /// the page it was tried on, such as /product/7
    pub path: String,
    pub css: String,
    pub html: String,
    /// where it leads, if it leads to another page
    pub to: String,
    /// what the page asked the server for
    pub sent: Vec<String>,
    pub changed: Vec<String>,
    /// what pressing it a second time does: "back", "more", "nothing", "gone", or empty if nobody knows
    pub again: String,
    /// it only shows up while the mouse is over this
    pub over: String,
    /// the page right after pressing it, kept like the pages of the visitors
    pub state: String,
}

/// How far a line is moved in. It begins with a tag, so there are only our own spaces before it.
fn deep(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The tag a line begins with, together with the spaces before it: `  <button`
fn tag(line: &str) -> &str {
    let from = deep(line) + 1;
    let name = line.get(from..).unwrap_or_default();
    let end = name.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')).unwrap_or(name.len());
    &line[..(from + end).min(line.len())]
}

/// Of three equal cards the second is gone: then the block should begin where the card begins, not in the middle of it.
fn slide(all: &[String], i: usize, n: usize) -> &[String] {
    let mut best = i;
    let mut k = i;
    while k > 0 && all[k - 1] == all[k + n - 1] {
        if deep(&all[k - 1]) < deep(&all[best]) {
            best = k - 1;
        }
        k -= 1;
    }
    &all[best..best + n]
}

/// Collects what has changed.
struct Changes {
    out: Vec<String>,
    /// lines of a new block to tell
    whole: usize,
}

impl Changes {
    /// Of a whole block only the outermost element is told, with the texts inside it.
    fn blocks(&mut self, word: &str, list: &[String]) {
        let mut k = 0;
        while k < list.len() {
            let end = (k + 1..list.len()).find(|&i| deep(&list[i]) <= deep(&list[k])).unwrap_or(list.len());
            self.block(word, &list[k..end]);
            k = end;
        }
    }

    fn block(&mut self, word: &str, list: &[String]) {
        if self.whole > 0 && word == "new" && list.len() > 1 {
            let from = deep(&list[0]);
            let mut said = String::from("new:");
            for l in list.iter().take(self.whole) {
                said += &format!("\n  {}", cut(&l[from..], 160));
            }
            if list.len() > self.whole {
                said += &format!("\n  … {} more lines", list.len() - self.whole);
            }
            self.out.push(said);
            return;
        }
        let texts: Vec<&str> = list[1..].iter().map(|l| l.rsplit_once('>').map_or(&**l, |(_, t)| t)).filter(|t| !t.is_empty()).collect();
        let inside = if texts.is_empty() { String::new() } else { format!(" with \"{}\" in it", cut(&texts.join(" | "), 120)) };
        self.out.push(format!("{word}: {}{inside}", js::trim(&list[0])));
    }

    /// `gone` has become `fresh`, somehow. The same tag at the same depth is the same element, only different.
    fn swap(&mut self, gone: &[String], mut fresh: &[String]) {
        let mut left: Vec<String> = Vec::new();
        for g in gone {
            let Some(k) = fresh.iter().position(|f| tag(f) == tag(g)) else {
                left.push(g.clone());
                continue;
            };
            self.blocks("gone", &std::mem::take(&mut left));
            self.blocks("new", &fresh[..k]);
            self.out.push(format!("{} is now {}", js::trim(g), js::trim(&fresh[k])));
            fresh = &fresh[k + 1..];
        }
        self.blocks("gone", &left);
        self.blocks("new", fresh);
    }

    /// `n` lines from `i` on are gone, `m` lines from `j` on are new.
    fn flush(&mut self, x: &[String], y: &[String], (i, j, n, m): (usize, usize, usize, usize)) {
        match (n, m) {
            (0, 0) => {}
            (_, 0) => self.blocks("gone", slide(x, i, n)),
            (0, _) => self.blocks("new", slide(y, j, m)),
            _ => self.swap(&x[i..i + n], &y[j..j + m]),
        }
    }
}

/// How long the longest common part is from every pair of lines on, the way "diff" does it. One row for every line of `x`.
fn common(x: &[String], y: &[String]) -> Vec<u32> {
    let w = y.len() + 1;
    let mut t = vec![0; (x.len() + 1) * w];
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            t[i * w + j] = if x[i] == y[j] { t[(i + 1) * w + j + 1] + 1 } else { t[(i + 1) * w + j].max(t[i * w + j + 1]) };
        }
    }
    t
}

/// What is different between two lists of lines, in words. `max`: changes to tell, 8 is usual.
/// `whole`: new blocks are told with up to so many lines of what is inside, 0 for only the outermost element.
pub fn changes(a: &[String], b: &[String], max: usize, whole: usize) -> Vec<String> {
    let from = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[from..], &b[from..]);
    let same = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
    let (x, y) = (&a[..a.len() - same], &b[..b.len() - same]);
    if x.len() * y.len() > 4_000_000 {
        return vec![format!("almost everything is new ({} lines are now {})", x.len(), y.len())];
    }
    let (t, w) = (common(x, y), y.len() + 1);
    let mut found = Changes { out: Vec::new(), whole };
    let (mut i, mut j, mut n, mut m) = (0, 0, 0, 0);
    loop {
        let (a, b) = (i + n, j + m);
        if a >= x.len() && b >= y.len() {
            found.flush(x, y, (i, j, n, m));
            break;
        }
        if a < x.len() && b < y.len() && x[a] == y[b] {
            found.flush(x, y, (i, j, n, m));
            (i, j, n, m) = (a + 1, b + 1, 0, 0);
        } else if b >= y.len() || (a < x.len() && t[(a + 1) * w + b] >= t[a * w + b + 1]) {
            n += 1;
        } else {
            m += 1;
        }
    }
    let mut out = found.out;
    if out.len() > max {
        let more = format!("and {} more changes", out.len() - max);
        out.truncate(max);
        out.push(more);
    }
    out
}

/// How a visitor got to a page
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    pub start: String,
    pub acts: Vec<Act>,
}

/// The shortest way that a visitor took to every page they saw: id of the page -> way.
pub fn ways(visits: &[Visit]) -> IndexMap<String, Way> {
    let mut best: IndexMap<String, Way> = IndexMap::new();
    for v in visits {
        for t in v.turns.iter().filter(|t| !t.state.is_empty()) {
            let did = |a: &&Act| a.ok && !matches!(a.cmd.verb, Verb::Wait | Verb::Scroll | Verb::Read | Verb::Note);
            let acts: Vec<&Act> = v.acts.iter().take(t.acts).filter(did).collect();
            if best.get(&t.state).is_none_or(|w| w.acts.len() > acts.len()) {
                best.insert(t.state.clone(), Way { start: v.turns[0].url.clone(), acts: acts.into_iter().cloned().collect() });
            }
        }
    }
    best
}

/// What `probe` works with. `Probe { known: &proofs, ..Probe::new(&browser, &app, &states, &visits) }`
#[derive(Clone, Copy)]
pub struct Probe<'a> {
    pub browser: &'a Browser,
    pub app: &'a App,
    pub states: &'a States,
    pub visits: &'a [Visit],
    /// was tried before and does not have to be tried again
    pub known: &'a [Proof],
    /// it is a website in real use, so nothing is pressed
    pub live: bool,
    /// copies at the same time
    pub parallel: usize,
    /// controls to try at most
    pub max: usize,
    /// how many of a kind
    pub twice: usize,
}

impl<'a> Probe<'a> {
    pub fn new(browser: &'a Browser, app: &'a App, states: &'a States, visits: &'a [Visit]) -> Self {
        Probe { browser, app, states, visits, known: &[], live: false, parallel: 6, max: 60, twice: 2 }
    }
}

/// One control that will be pressed
struct Job {
    key: String,
    state: Arc<State>,
    way: Way,
    control: Thing,
}

/// Finds what is unclear on all pages the visitors saw and tries it out.
pub async fn probe(o: Probe<'_>) -> Result<Vec<Proof>> {
    // An unclear control has no name that could warn anybody. It may be the one that deletes the account.
    if o.live {
        return Ok(Vec::new());
    }
    let jobs = jobs(&o).await?;
    let tried = jobs.into_iter().map(|j| async move {
        let copy = o.app.take().await?;
        let proof = press(&o, &copy.url, &j).await;
        copy.stop().await;
        proof
    });
    let tried: Vec<Option<Proof>> = stream::iter(tried).buffered(o.parallel.max(1)).try_collect().await?;
    Ok(tried.into_iter().flatten().collect())
}

/// What is worth trying. Two of a kind show what is the same for all of them and what is not.
async fn jobs(o: &Probe<'_>) -> Result<Vec<Job>> {
    let known = ways(o.visits);
    // After a long way it is only seldom possible to get to the same place again.
    let far = |s: &State| known.get(&s.id).map(|w| w.acts.len()).filter(|n| *n <= 6);
    let mut all: Vec<Arc<State>> = o.states.all().into_iter().filter(|s| far(s).is_some()).collect();
    all.sort_by_key(|s| far(s));
    let found = States::open(o.browser, &all, |p, _| async move { things(&p).await }, Frozen { plain: false, ..Frozen::default() }).await?;
    let mut count: HashMap<String, usize> = HashMap::new();
    for p in o.known {
        *count.entry(p.key.clone()).or_default() += 1;
    }
    // The same link at the top of every page is only tried once, and nothing is tried again that was tried before.
    let mut same: HashSet<(String, String)> = o.known.iter().map(|p| (p.css.clone(), p.html.clone())).collect();
    let mut jobs: Vec<Job> = Vec::new();
    for (state, found) in all.iter().zip(found) {
        for control in found.into_iter().filter(|c| !c.clear) {
            let key = format!("{} {}", state.kind, control.kind);
            let n = count.get(&key).copied().unwrap_or_default();
            let twin = n > 0 && jobs.iter().any(|j| j.key == key && j.control.css == control.css);
            if n >= o.twice || twin || !same.insert((control.css.clone(), control.html.clone())) {
                continue;
            }
            count.insert(key.clone(), n + 1);
            jobs.push(Job { key, state: state.clone(), way: known[&state.id].clone(), control });
        }
    }
    jobs.retain(|j| !FIELDS.contains(&&*j.control.role));
    jobs.truncate(o.max);
    Ok(jobs)
}

/// Everything one can use on a page, as one text
fn list<'a>(all: impl Iterator<Item = (&'a String, &'a String)>) -> String {
    all.map(|(role, name)| format!("{role} {name}")).collect::<Vec<_>>().join("\n")
}

/// Is this the page as it was kept?
fn same(snap: &Snap, state: &State) -> bool {
    list(usable(snap).into_iter().map(|n| (&n.r, &n.n))) == list(state.controls.iter().map(|c| (&c.r, &c.n)))
}

/// The number of what this selector finds
async fn locate(page: &Page, css: &str) -> Result<Option<u32>> {
    let i = page.call("locate", json!([css])).await?;
    Ok(i.as_u64().and_then(|i| u32::try_from(i).ok()).filter(|i| *i != 0))
}

/// The page as one line per element
async fn lines(page: &Page) -> Result<Vec<String>> {
    Ok(serde_json::from_value(page.eval_with(inside::LINES, json!([])).await?)?)
}

async fn begin(page: &Page, site: &str, path: &str, guard: &Arc<Guard>) -> Result<Session> {
    page.goto(Url::parse(site)?.join(path)?.as_str()).await?;
    let mut s = Session::new(page.clone(), session::Visit { guard: guard.clone(), ..session::Visit::default() });
    s.see().await?;
    Ok(s)
}

/// Brings a fresh copy into the same state again. Nothing if that does not work.
async fn reach(page: &Page, site: &str, j: &Job, guard: &Arc<Guard>) -> Result<Option<Session>> {
    let s = begin(page, site, &j.state.path, guard).await?;
    if same(&s.snap, &j.state) {
        return Ok(Some(s));
    }
    let mut s = begin(page, site, &path_of(&j.way.start), guard).await?;
    for a in &j.way.acts {
        let i = match a.print.as_ref().filter(|p| !p.css.is_empty()) {
            Some(p) => locate(page, &p.css).await?,
            None => None,
        };
        if a.cmd.i.is_some() && i.is_none() {
            return Ok(None);
        }
        s.act(&Cmd { i: i.or(a.cmd.i), ..a.cmd.clone() }, None).await?;
    }
    Ok(same(&s.snap, &j.state).then_some(s))
}

/// Presses one control in one copy. What goes wrong on the page is no proof, and no error either.
async fn press(o: &Probe<'_>, site: &str, j: &Job) -> Result<Option<Proof>> {
    let page = o.browser.new_page(Open { plain: true, ..Open::default() }).await?;
    let proof = tried(o, site, &page, j).await;
    page.close().await;
    Ok(proof.unwrap_or_default())
}

fn click(i: u32) -> Cmd {
    Cmd { i: Some(i), ..Cmd::new(Verb::Click) }
}

async fn tried(o: &Probe<'_>, site: &str, page: &Page, j: &Job) -> Result<Option<Proof>> {
    let c = &j.control;
    let guard = Arc::new(Guard::new(Rules { allow: Allow::All, only: realm(site, &o.app.config.hosts), ..Rules::default() }));
    enter(page, site, &o.app.config.enter).await?;
    let Some(mut s) = reach(page, site, j, &guard).await? else { return Ok(None) };
    let Some(i) = locate(page, &c.css).await? else { return Ok(None) };
    let was = Url::parse(&page.here().await?.url)?;
    let before = lines(page).await?;
    let asked: HashSet<String> = page.requests().into_iter().map(|q| q.id).collect();
    if !c.by.is_empty() {
        // A plain reading does not show it. So it is added by hand, together with what the mouse has to be over.
        let hov = locate(page, &c.by).await?.unwrap_or_default();
        let node = Node { k: Kind::Control, p: -1, i, r: c.role.clone(), n: c.name.clone(), hov, ..Node::default() };
        Arc::make_mut(&mut s.snap).nodes.push(node);
    }
    let r = s.act(&click(i), None).await?;
    let now = page.here().await?;
    let mut proof = Proof {
        key: j.key.clone(),
        page: j.state.kind.clone(),
        path: j.state.path.clone(),
        css: c.css.clone(),
        html: c.html.clone(),
        over: c.over.clone(),
        ..Proof::default()
    };
    // Nobody has to go to another website to know that it leads there.
    let link = r.node.as_ref().map(|n| &*n.u).filter(|u| r.blocked && !u.is_empty());
    let led = was.join(link.unwrap_or(&r.here.url))?;
    if guard.address(led.as_str()).is_some() {
        let place = if led.scheme().starts_with("http") { format!(", {}{}", host(&led), cut(led.path(), 60)) } else { String::new() };
        return Ok(Some(Proof { to: format!("another website{place}"), ..proof }));
    }
    if !r.ok {
        return Ok(None);
    }
    for q in page.requests().into_iter().filter(|q| !asked.contains(&q.id)) {
        let sent = format!("{} {}", q.method, cut(&q.url.replacen(site, "", 1), 80));
        if proof.sent.len() < 4 && !proof.sent.contains(&sent) {
            proof.sent.push(sent);
        }
    }
    let is = Url::parse(&now.url)?;
    if was.origin() != is.origin() || was.path() != is.path() {
        let place = if was.origin() == is.origin() { "" } else { host(&is) };
        let title = if now.title.is_empty() { String::new() } else { format!(" \"{}\"", now.title) };
        return Ok(Some(Proof { to: format!("{place}{}{}{title}", is.path(), search(&is)), ..proof }));
    }
    let after = lines(page).await?;
    proof.changed = changes(&before, &after, 8, 0);
    if is != was {
        proof.changed.insert(0, format!("the address is now {}", path(&is)));
    }
    if after == before {
        return Ok(Some(proof));
    }
    proof.state = o.states.take(page, &s.snap, true).await;
    proof.again = again(page, &mut s, &c.css, &is, [&before, &after]).await?;
    Ok(Some(proof))
}

/// What pressing it a second time does
async fn again(page: &Page, s: &mut Session, css: &str, at: &Url, [before, after]: [&[String]; 2]) -> Result<String> {
    let Some(i) = locate(page, css).await? else { return Ok("gone".into()) };
    if !s.act(&click(i), None).await?.ok || Url::parse(&page.here().await?.url)?.path() != at.path() {
        return Ok(String::new());
    }
    let then = lines(page).await?;
    let what = if then == before {
        "back"
    } else if then == after {
        "nothing"
    } else {
        "more"
    };
    Ok(what.into())
}

/// The website of an address, with its port
fn host(u: &Url) -> &str {
    &u[Position::BeforeHost..Position::AfterPort]
}

fn search(u: &Url) -> String {
    u.query().filter(|q| !q.is_empty()).map_or_else(String::new, |q| format!("?{q}"))
}

/// A proof as lines for the AI that writes the names.
pub fn proof_text(p: &Proof) -> String {
    let mut out = format!("{}\n  at {}", p.html, p.css);
    if !p.over.is_empty() {
        out += &format!("\n  it only shows up while the mouse is over: {}", cut(&p.over, 80));
    }
    if !p.to.is_empty() {
        out += &format!("\n  pressing it opens {}", p.to);
    } else {
        if !p.sent.is_empty() {
            out += &format!("\n  pressing it sends {}", p.sent.join(", "));
        }
        out += if p.changed.is_empty() { "\n  after that nothing is different" } else { "\n  after that:" };
        for c in &p.changed {
            out += &format!("\n    {}", cut(c, 330));
        }
    }
    out += match &*p.again {
        "back" => "\n  pressing it again takes it all back: it is a switch",
        "nothing" => "\n  pressing it again changes nothing more",
        "gone" => "\n  after that it is gone",
        "more" => "\n  pressing it again changes more",
        _ => "",
    };
    out
}
