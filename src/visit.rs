//! One visitor, one task, one fresh copy of the site.

use crate::app::{App, enter, realm};
use crate::config::Task;
use crate::judge::{Told, Verdict, exact, judge};
use crate::patch::{Fix, build};
use crate::view::{MAX, VISITOR, view};
use futures_util::future::BoxFuture;
use pacenote::agent::{Agent, Finished, Memory, Options, Strong, View};
use pacenote::ai::{Ai, Answer, Question};
use pacenote::engine::{Browser, Open, Page};
use pacenote::guard::Allow;
use pacenote::notes::Notes;
use pacenote::session::{On, Session};
use pacenote::trace::{Did, Ended, Trace};
use pacenote::trail::Act;
use pacenote::{Error, Result, Snap, Spent, Verb};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use tokio_util::sync::CancellationToken;
use url::Url;

/// Which of these elements has something from which fix? Runs inside the page.
const OWNERS: &str = "(refs) => { const known = new Map(refs.map((i) => [window.__pacenote.elementOf(i), i])); return window.unsnag.check().filter((c) => !c.why && known.has(c.el)).map((c) => [known.get(c.el), c.fix]); }";

/// The fixes follow a change of the page a moment later. On a slow computer the visitor would look before that, and blame
/// the fixes. So they are brought up to date before every reading. Runs right after the reader has come into the page.
const FIRST: &str = "(() => { const P = window.__pacenote; let read; if (P) Object.defineProperty(P, 'plain', { configurable: true, set: (f) => { read = f; }, get: () => read && ((...a) => { try { window.unsnag.check(); } catch { /* none yet */ } return read(...a); }) }); })();";

/// One look at a page, and what was done after it
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Turn {
    pub url: String,
    pub title: String,
    /// the id of the page in `States`, empty if it was not kept
    pub state: String,
    /// how much had been done before
    pub acts: usize,
    /// element and the fix that is on it
    pub fixes: Vec<(u32, usize)>,
    pub did: Vec<Did>,
}

/// How a visit went
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Visit {
    /// name of the task
    pub task: String,
    pub ok: bool,
    /// what went wrong
    pub why: String,
    /// it had worked, but the visitor did not know and gave up or went on
    pub done: bool,
    /// what the visitor said at the end: "done" or "fail"
    pub said: String,
    pub answer: String,
    pub model: String,
    /// how often the AI had to think
    pub steps: usize,
    pub turns: Vec<Turn>,
    /// everything that was done, for repeating it
    pub acts: Vec<Act>,
    /// the fixes on the controls it pressed or filled in
    pub used: Vec<usize>,
    pub spent: Spent,
    pub ms: u64,
    /// for the replay
    pub trace: Trace,
    /// why the AI did not answer. Such a try does not count
    pub broken: String,
}

impl Visit {
    /// What was done between look `i` and the next one
    pub fn acts_of(&self, i: usize) -> &[Act] {
        let to = self.turns.get(i + 1).map_or(self.acts.len(), |t| t.acts.min(self.acts.len()));
        let from = self.turns.get(i).map_or(to, |t| t.acts.min(to));
        &self.acts[from..to]
    }
}

/// Where the pages go that a visitor sees
pub trait Keep: Send + Sync {
    /// Keeps the page as it is now. Returns its id, or an empty text.
    fn take<'a>(&'a self, page: &'a Page, snap: &'a Snap) -> BoxFuture<'a, String>;
}

/// What a visitor is sent out with. `Errand { fixes: &fixes, ..Errand::new(&browser, &app, &task, ai, judge) }`
#[derive(Clone)]
pub struct Errand<'a> {
    pub browser: &'a Browser,
    pub app: &'a App,
    pub task: &'a Task,
    /// the AI that visits
    pub ai: Arc<dyn Ai>,
    /// the AI that reads the result
    pub judge: Arc<dyn Ai>,
    /// where the pages are kept that it sees: `Some(states.clone())` with an `Arc<States>`
    pub states: Option<Arc<dyn Keep>>,
    pub fixes: &'a [Fix],
    /// steps it may take
    pub steps: usize,
    /// a website in real use: what pays, deletes or sends is left alone
    pub live: bool,
    pub signal: Option<CancellationToken>,
    pub on: Option<On>,
}

impl<'a> Errand<'a> {
    pub fn new(browser: &'a Browser, app: &'a App, task: &'a Task, ai: Arc<dyn Ai>, judge: Arc<dyn Ai>) -> Self {
        Errand { browser, app, task, ai, judge, states: None, fixes: &[], steps: 20, live: false, signal: None, on: None }
    }
}

/// Sends one visitor to a fresh copy of the site and looks at what came of it.
pub async fn visit(o: Errand<'_>) -> Result<Visit> {
    let mut again = 0;
    loop {
        let copy = o.app.take().await?;
        let r = once(&o, &copy.url).await;
        copy.stop().await;
        let r = r?;
        if r.broken.is_empty() {
            return Ok(r);
        }
        // An AI that does not answer is no fault of the website, so this try does not count.
        if again >= 2 || o.signal.as_ref().is_some_and(CancellationToken::is_cancelled) {
            return Err(Error::new(format!("{} does not answer: {}", o.ai.model(), r.broken)));
        }
        again += 1;
    }
}

async fn once(o: &Errand<'_>, site: &str) -> Result<Visit> {
    let after = if o.fixes.is_empty() { Vec::new() } else { vec![build(o.fixes, ""), FIRST.into()] };
    let page = o.browser.new_page(Open { plain: true, after, ..Open::default() }).await?;
    let r = go(o, site, &page).await;
    page.close().await;
    r
}

async fn go(o: &Errand<'_>, site: &str, page: &Page) -> Result<Visit> {
    enter(page, site, &o.app.config.enter).await?;
    let start = Url::parse(site)?.join(if o.task.start.is_empty() { "/" } else { &o.task.start })?.to_string();
    let asked = Arc::new(Asked { ai: o.ai.clone(), broken: Mutex::default() });
    let reader = Arc::new(Reader {
        page: page.clone(),
        states: o.states.clone(),
        fixed: !o.fixes.is_empty(),
        at: Mutex::default(),
        turns: Mutex::default(),
    });
    let agent = Agent::new(Options {
        page: Some(page.clone()),
        start: start.clone(),
        ai: Some(asked.clone()),
        strong: Strong::Off,
        trails: Memory::Off,
        unchecked: true,
        allow: if o.live { Allow::None } else { Allow::All },
        only: realm(site, &o.app.config.hosts),
        system: Some(VISITOR.into()),
        view: Some(shows(reader.clone())),
        max_steps: u32::try_from(o.steps).ok(),
        signal: o.signal.clone(),
        on: o.on.clone(),
        ..Options::default()
    });
    let r = agent.run(&o.task.goal).await?;
    let (broken, turns) = (std::mem::take(&mut *lock(&asked.broken)), std::mem::take(&mut *lock(&reader.turns)));
    if broken.is_empty() && turns.is_empty() {
        let tip =
            if r.why.contains("not on the list") { ". If it belongs to your website, add it to \"hosts\" in unsnag.json" } else { "" };
        return Err(Error::new(format!("{start} could not be opened: {}{tip}", r.why)));
    }
    let told = Told { answer: &r.answer, told: &r.told, site, ai: Some(&*o.judge) };
    let verdict = match (&*broken, r.ok) {
        ("", true) => judge(page, o.task, told).await?,
        ("", false) => Verdict { why: r.why.clone(), ..Verdict::default() },
        _ => Verdict::default(),
    };
    // Who gives up may have been successful without knowing it. Asking the website that costs nothing.
    let done = broken.is_empty() && !r.ok && exact(&o.task.done) && judge(page, o.task, told).await.is_ok_and(|v| v.ok);
    Ok(written(o, r, turns, verdict, done, broken))
}

/// Puts together everything that is known about a visit.
fn written(o: &Errand<'_>, r: Finished, mut turns: Vec<Turn>, verdict: Verdict, done: bool, broken: String) -> Visit {
    let mut spent = r.spent;
    if let Some(more) = verdict.spent {
        spent.calls += more.calls;
        spent.input += more.input;
        spent.output += more.output;
        spent.cost += more.cost;
    }
    let mut trace = r.trace;
    for (t, step) in turns.iter_mut().zip(&trace.steps) {
        t.did = step.did.clone();
    }
    trace.goal = o.task.goal.clone();
    let why = broken.is_empty().then(|| verdict.why.clone());
    trace.result = Some(Ended { ok: verdict.ok, why, ..trace.result.unwrap_or_default() });
    trace.spent = Some(spent);
    let mut v = Visit {
        task: o.task.name.clone(),
        ok: verdict.ok,
        why: verdict.why,
        done,
        said: if r.ok { "done" } else { "fail" }.into(),
        answer: r.answer,
        model: o.ai.model().into(),
        steps: r.turns as usize,
        turns,
        acts: r.acts,
        used: Vec::new(),
        spent,
        ms: r.ms,
        trace,
        broken,
    };
    v.used = used(&v);
    v
}

/// The fixes on everything that was pressed or filled in, each once.
fn used(v: &Visit) -> Vec<usize> {
    let mut out = Vec::new();
    for (i, t) in v.turns.iter().enumerate() {
        for a in v.acts_of(i).iter().filter(|a| a.ok) {
            for (_, fix) in t.fixes.iter().filter(|(n, _)| Some(*n) == a.cmd.i) {
                if !out.contains(fix) {
                    out.push(*fix);
                }
            }
        }
    }
    out
}

fn lock<T>(x: &Mutex<T>) -> MutexGuard<'_, T> {
    x.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The AI of the visitor. Remembers it if there was no answer.
struct Asked {
    ai: Arc<dyn Ai>,
    broken: Mutex<String>,
}

impl Ai for Asked {
    fn model(&self) -> &str {
        self.ai.model()
    }

    fn ask(&self, q: Question) -> BoxFuture<'_, Result<Answer>> {
        Box::pin(async move {
            let mut waiting = Waiting(Some(&self.broken));
            let r = self.ai.ask(q).await;
            waiting.0 = None;
            if let Err(e) = &r {
                *lock(&self.broken) = if e.text.is_empty() { "no answer".into() } else { e.text.clone() };
            }
            r
        })
    }
}

/// A question that nobody waits for any more has no answer either.
struct Waiting<'a>(Option<&'a Mutex<String>>);

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if let Some(broken) = self.0 {
            *lock(broken) = "stopped".into();
        }
    }
}

/// Where the visitor is on a long page
struct Spot {
    /// commands that have been looked at
    done: usize,
    part: usize,
    parts: usize,
}

impl Default for Spot {
    fn default() -> Self {
        Spot { done: 0, part: 0, parts: 1 }
    }
}

impl Spot {
    /// Scrolling goes to the next part of a page, and a new page starts at the top.
    fn follow(&mut self, acts: &[Act]) {
        for a in acts.iter().skip(self.done) {
            let value = a.cmd.value.as_deref().unwrap_or_default().to_lowercase();
            if a.moved {
                self.part = 0;
            } else if a.cmd.verb == Verb::Scroll && (value.contains("up") || value.contains("top")) {
                self.part = self.part.saturating_sub(1);
            } else if a.cmd.verb == Verb::Scroll {
                self.part = (self.part + 1).min(self.parts - 1);
            }
        }
        self.done = self.done.max(acts.len());
    }
}

/// Shows the page to the visitor and keeps what it saw.
struct Reader {
    page: Page,
    states: Option<Arc<dyn Keep>>,
    /// are there fixes on the page?
    fixed: bool,
    at: Mutex<Spot>,
    turns: Mutex<Vec<Turn>>,
}

fn shows(reader: Arc<Reader>) -> View {
    Arc::new(move |s| {
        let reader = reader.clone();
        Box::pin(async move { Ok(reader.look(s).await) })
    })
}

impl Reader {
    async fn look(&self, s: &Session) -> Notes {
        let v = {
            let mut at = lock(&self.at);
            at.follow(&s.acts);
            let v = view(&s.snap, MAX, at.part);
            (at.part, at.parts) = (v.part, v.parts);
            v
        };
        let state = match &self.states {
            Some(states) => states.take(&self.page, &s.snap).await,
            None => String::new(),
        };
        let fixes = if self.fixed { self.owners(&s.snap).await.unwrap_or_default() } else { Vec::new() };
        lock(&self.turns).push(Turn {
            url: s.here.url.clone(),
            title: s.here.title.clone(),
            state,
            acts: s.acts.len(),
            fixes,
            did: Vec::new(),
        });
        Notes { text: v.text, whole: v.whole, seen: v.seen, controls: v.controls, ..Notes::default() }
    }

    /// Which fix is on which element
    async fn owners(&self, snap: &Snap) -> Result<Vec<(u32, usize)>> {
        let all: Vec<u32> = snap.nodes.iter().filter(|n| n.i != 0 && !n.off).map(|n| n.i).collect();
        Ok(serde_json::from_value(self.page.eval_with(OWNERS, json!([all])).await?)?)
    }
}
