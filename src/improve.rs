//! The whole thing: visitors try, the places where they got stuck are looked into, fixes are written
//! and checked, and new visitors try again. Only what really helps is kept.

use crate::app::{App, side_by_side};
use crate::config::{Config, Task};
use crate::fix::{Axe, Dropped, Goals, Note, Write, choose, review, write};
use crate::judge::untouched;
use crate::patch::{Fix, Patch, fits, same};
use crate::probe::{Probe, Proof, probe};
use crate::safe::{painter, rules, same_look};
use crate::snags::{Place, places, snags_of};
use crate::states::{State, States};
use crate::stats::{Compared, compare};
use crate::visit::{Errand, Keep, Visit, visit};
use indexmap::IndexMap;
use pacenote::ai::{Ai, AiOptions, make_ai};
use pacenote::engine::{Browser, Launch};
use pacenote::{Error, Result, Spent, js};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ops::Range;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use tokio_util::sync::CancellationToken;

/// What is going on, for whoever watches a run
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// a sentence for people
    Note(String),
    /// `init` has looked at these pages
    Looked {
        pages: Vec<String>,
    },
    /// `init` has thought of these tasks. `again`: the ones that did not work, corrected
    Drafted {
        tasks: Vec<String>,
        again: bool,
    },
    /// `init` has tried a task
    Tried {
        task: String,
        ok: bool,
        why: String,
    },
    /// visitors are on their way. `tries`: how many
    Tour {
        phase: String,
        tries: usize,
        model: String,
    },
    /// one of them is back
    Visit {
        phase: String,
        task: String,
        ok: bool,
        why: String,
        steps: usize,
    },
    /// all of them are back. `ok`: how many had success
    Toured {
        phase: String,
        ok: usize,
        tries: usize,
        steps: usize,
    },
    /// what is unclear on so many pages is tried out now
    Probing {
        pages: usize,
    },
    Probed {
        controls: usize,
    },
    /// the fixer writes, for these kinds of pages
    Writing {
        pages: Vec<String>,
    },
    /// `open`: how many things still have no name
    Checked {
        fixes: usize,
        notes: Vec<Note>,
        open: usize,
    },
    Repairing {
        notes: usize,
    },
    /// `kept`: it is the best so far
    Round {
        round: usize,
        kept: bool,
        fixes: usize,
    },
    Safe {
        pages: usize,
        pictures: bool,
        axe: Axe,
    },
}

pub type On = Arc<dyn Fn(Event) + Send + Sync>;
/// Makes an AI from its name
pub type Make = Arc<dyn Fn(&str, AiOptions) -> Arc<dyn Ai> + Send + Sync>;

/// What compares the pictures of the pages
#[derive(Clone, Default)]
pub enum Pictures {
    /// Chrome, if there is one on this computer
    #[default]
    Auto,
    None,
    With(Browser),
}

/// How a run is watched and stopped, and what it uses. Everything has a sensible default.
#[derive(Clone, Default)]
pub struct Options {
    /// hears about everything that happens
    pub on: Option<On>,
    pub signal: Option<CancellationToken>,
    /// the fixes from last time, to go on with
    pub fixes: Vec<Fix>,
    /// `make_ai` if not set
    pub make: Option<Make>,
    /// a browser that is open already. It stays open
    pub browser: Option<Browser>,
    pub pictures: Pictures,
}

/// Which AI has done what
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Models {
    pub visitor: String,
    pub fixer: String,
    pub judge: String,
}

/// An element, and what a fix gives it
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Example {
    pub path: String,
    pub html: String,
    pub set: IndexMap<String, String>,
}

/// What came of one fix
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Named {
    /// how many elements it finds on the kept pages
    pub hits: usize,
    pub examples: Vec<Example>,
    /// how many tries made use of it. Nothing for what cannot be used, such as the name of a group
    pub used: Option<usize>,
}

/// One round of fixing
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Round {
    pub ok: usize,
    pub tries: usize,
    pub steps: usize,
    pub fixes: usize,
    pub kept: bool,
}

/// The two promises: people do not notice the fixes, and no rule is broken by them
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Safe {
    /// on how many pages it was checked
    pub pages: usize,
    /// were pictures compared as well?
    pub pictures: bool,
    pub axe: Axe,
}

/// How another AI did
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Also {
    pub model: String,
    pub before: Vec<Visit>,
    pub after: Vec<Visit>,
    pub all: Compared,
}

/// Everything that came of `improve`, in the order in which it is written down
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub date: String,
    /// its address, if it has one that stays
    pub site: String,
    pub models: Models,
    pub tasks: Vec<Task>,
    pub fixes: Vec<Fix>,
    /// how many kinds of things still have no name, for every kind of page
    pub left: IndexMap<String, usize>,
    /// examples for every fix
    pub named: Vec<Named>,
    pub dropped: Vec<Dropped>,
    pub before: Vec<Visit>,
    /// new tries with the final fixes, that nothing was chosen by
    pub after: Vec<Visit>,
    /// before and after of all tasks
    pub all: Compared,
    /// the same, only of the tasks the fixer never knew about
    pub hold: Option<Compared>,
    pub rounds: Vec<Round>,
    /// where visitors got stuck before
    pub places: Vec<Place>,
    /// what the unclear controls do
    pub proofs: Vec<Proof>,
    pub safe: Safe,
    /// other AIs
    pub also: Vec<Also>,
    pub spent: Spent,
    pub ms: u64,
    /// Tasks that once worked with other fixes, and how well. `improve` leaves it empty, whoever knows the old patch fills it in.
    #[serde(default, skip_serializing_if = "IndexMap::is_empty")]
    pub lost: IndexMap<String, String>,
}

/// How a task went in `check`
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tried {
    pub task: String,
    pub hold: bool,
    pub tries: Vec<bool>,
    pub ok: bool,
    pub steps: usize,
    pub why: String,
    /// how it went when the fixes were made, such as "3/3". Empty if nobody knows
    pub was: String,
    /// it worked then, and does not any more
    pub lost: bool,
}

/// A fix that finds nothing any more on a page it is made for, while something new has no name there
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stale {
    pub fix: Fix,
    pub page: String,
}

/// Everything that came of `check`
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub tasks: Vec<Tried>,
    pub stale: Vec<Stale>,
    /// share of the tasks that work, from 0 to 1
    pub rate: f64,
    pub visits: Vec<Visit>,
    pub spent: Spent,
    pub model: String,
}

/// More tasks done is better. If it is the same number, fewer steps are better.
fn better(a: &[Visit], b: &[Visit]) -> bool {
    let sum = |l: &[Visit]| (l.iter().filter(|v| v.ok).count(), l.iter().map(|v| v.steps).sum::<usize>());
    let ((ok, steps), (was, before)) = (sum(a), sum(b));
    ok > was || (ok == was && steps < before)
}

/// What every fix gives, how many tries made use of it, and how many kinds of things are left without a name on every kind of page.
async fn named(browser: &Browser, pages: &[Arc<State>], fixes: &[Fix], visits: &[Visit]) -> Result<(IndexMap<String, usize>, Vec<Named>)> {
    if fixes.is_empty() {
        return Ok(Default::default());
    }
    let r = review(browser, pages, fixes, &Goals::new()).await?;
    let offered: HashSet<usize> = visits.iter().flat_map(|v| &v.turns).flat_map(|t| &t.fixes).map(|x| x.1).collect();
    let one = |(k, &hits): (usize, &usize)| Named {
        hits,
        examples: r
            .samples
            .iter()
            .filter(|s| s.fix == k)
            .map(|s| Example { path: s.path.clone(), html: s.html.clone(), set: s.set.clone() })
            .collect(),
        used: offered.contains(&k).then(|| visits.iter().filter(|v| v.used.contains(&k)).count()),
    };
    let named = r.hits.iter().enumerate().map(one).collect();
    Ok((r.left, named))
}

/// Of every kind of page the one most visitors saw, and up to 6 others that show something new
fn typical(pages: Vec<Arc<State>>) -> Vec<Arc<State>> {
    let mut kinds: IndexMap<String, Vec<Arc<State>>> = IndexMap::new();
    for s in pages {
        kinds.entry(s.kind.clone()).or_default().push(s);
    }
    kinds.values().flat_map(|list| choose(list, 6)).collect()
}

/// All visits before against all visits after
fn against(before: &[Visit], after: &[Visit]) -> Compared {
    compare(&before.iter().collect::<Vec<_>>(), &after.iter().collect::<Vec<_>>())
}

/// The time as JavaScript writes it: 2026-12-31T01:49:20.123Z
fn iso(time: SystemTime) -> String {
    let ms = time.duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64;
    let (day, rest) = (ms / 86_400_000, ms % 86_400_000);
    // The year begins in March here, so that the odd day of a leap year is the last one.
    let z = day + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + u64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}.{:03}Z", rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60, rest % 1000)
}

fn lock<T>(x: &Mutex<T>) -> MutexGuard<'_, T> {
    x.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Everything a run needs: a browser, copies of the site, and the AIs.
pub struct Crew {
    pub app: App,
    pub browser: Browser,
    /// it was started for this run
    own: bool,
    on: Option<On>,
    signal: Option<CancellationToken>,
    make: Make,
    /// the AI that visits
    pub model: String,
    pub fixer: Arc<dyn Ai>,
    pub judge: Arc<dyn Ai>,
    /// tasks of which is known that the site forgets them again
    clean: Mutex<HashSet<String>>,
    spent: Mutex<Spent>,
}

/// How visitors are sent out: every task, as often as `tries` says, each on a fresh copy of the site
pub struct Tour<'a> {
    pub phase: &'a str,
    pub tasks: &'a [&'a Task],
    pub fixes: &'a [Fix],
    /// where the pages go that a visitor of this task sees
    pub states: &'a (dyn Fn(&Task) -> Option<Arc<States>> + Sync),
    /// another AI than the usual one
    pub model: Option<&'a str>,
    pub tries: usize,
}

impl<'a> Tour<'a> {
    /// Without fixes, and the pages are not kept
    pub fn new(phase: &'a str, tasks: &'a [&'a Task], tries: usize) -> Tour<'a> {
        Tour { phase, tasks, fixes: &[], states: &|_| None, model: None, tries }
    }
}

impl Crew {
    pub async fn open(config: &Config, o: &Options) -> Result<Crew> {
        let on = o.on.clone();
        let say = move |text: &str| on.iter().for_each(|on| on(Event::Note(text.into())));
        let browser = match &o.browser {
            Some(browser) => browser.clone(),
            None => Browser::launch(Launch { browser: config.browser, say: Some(Arc::new(say)), ..Launch::default() }).await?,
        };
        let make = o.make.clone().unwrap_or_else(|| Arc::new(|name: &str, o: AiOptions| make_ai(name, o) as Arc<dyn Ai>));
        let minds = config.minds();
        Ok(Crew {
            app: App::new(config.clone()),
            browser,
            own: o.browser.is_none(),
            on: o.on.clone(),
            signal: o.signal.clone(),
            model: minds.model,
            fixer: make(&minds.fixer, AiOptions { patience: Some(900_000), ..AiOptions::default() }),
            judge: make(&minds.judge, AiOptions::default()),
            make,
            clean: Mutex::default(),
            spent: Mutex::default(),
        })
    }

    fn tell(&self, e: Event) {
        if let Some(on) = &self.on {
            on(e);
        }
    }

    /// An error if somebody has stopped it.
    fn going(&self) -> Result<()> {
        if self.signal.as_ref().is_some_and(CancellationToken::is_cancelled) { Err(Error::new("stopped")) } else { Ok(()) }
    }

    fn pay(&self, more: Spent) {
        let mut s = lock(&self.spent);
        s.calls += more.calls;
        s.input += more.input;
        s.output += more.output;
        s.cost += more.cost;
    }

    pub fn spent(&self) -> Spent {
        *lock(&self.spent)
    }

    /// Is all the money spent?
    fn broke(&self) -> bool {
        self.app.config.max_cost != 0.0 && self.spent().cost >= self.app.config.max_cost
    }

    /// A check that is passed before anybody has done anything proves nothing. Asking costs nothing.
    pub async fn fair(&self, tasks: &[Task]) -> Result<()> {
        let config = &self.app.config;
        let jobs = tasks.iter().filter(|t| t.done.exact).map(|task| async move {
            self.going()?;
            let early = untouched(&self.browser, &self.app, task, None).await?;
            if !early.broken.is_empty() {
                return Err(Error::new(format!("\"{}\": {}", task.name, early.broken)));
            }
            if early.passed {
                let asks = if !config.site.is_empty() && config.reset.is_empty() {
                    "Either it was done on this site before, then the site has to be put back (\"reset\" in unsnag.json). Or the check asks"
                } else {
                    "It asks"
                };
                return Err(Error::new(format!(
                    "The check of \"{}\" is passed before anybody has done anything. {asks} for something that is always true.",
                    task.name
                )));
            }
            Ok(())
        });
        side_by_side(jobs, config.parallel).await?;
        Ok(())
    }

    /// Sends out visitors and waits until all of them are back.
    pub async fn tour(&self, o: Tour<'_>) -> Result<Vec<Visit>> {
        let model = o.model.unwrap_or(&self.model);
        let ai = (self.make)(model, AiOptions { effort: Some("medium".into()), ..AiOptions::default() });
        let jobs: Vec<&Task> = std::iter::repeat_n(o.tasks, o.tries).flatten().copied().collect();
        self.tell(Event::Tour { phase: o.phase.into(), tries: jobs.len(), model: model.into() });
        let visits = side_by_side(jobs.into_iter().map(|task| self.send(task, &o, &ai)), self.app.config.parallel).await?;
        self.tell(Event::Toured {
            phase: o.phase.into(),
            ok: visits.iter().filter(|v| v.ok).count(),
            tries: visits.len(),
            steps: visits.iter().map(|v| v.steps).sum(),
        });
        Ok(visits)
    }

    async fn send(&self, task: &Task, o: &Tour<'_>, ai: &Arc<dyn Ai>) -> Result<Visit> {
        self.going()?;
        let config = &self.app.config;
        let errand = Errand {
            states: (o.states)(task).map(|s| s as Arc<dyn Keep>),
            fixes: o.fixes,
            steps: config.steps,
            live: config.live,
            signal: self.signal.clone(),
            ..Errand::new(&self.browser, &self.app, task, ai.clone(), self.judge.clone())
        };
        let v = visit(errand).await?;
        self.pay(v.spent);
        // The first one who did it shows whether the site forgets it again. If not, the next one would find it done.
        if (v.ok || v.done) && task.done.exact && lock(&self.clean).insert(task.name.clone()) {
            let after = untouched(&self.browser, &self.app, task, None).await?;
            if after.passed {
                return Err(Error::new(format!(
                    "The site keeps what visitors do: \"{}\" is still done when the next one comes, so the numbers would be wrong. Give every visitor a copy with data of its own (\"serve\" in unsnag.json), or say how to put the site back (\"reset\").",
                    task.name
                )));
            }
        }
        self.tell(Event::Visit { phase: o.phase.into(), task: v.task.clone(), ok: v.ok, why: v.why.clone(), steps: v.steps });
        Ok(v)
    }

    pub async fn close(&self) {
        self.app.close().await;
        if self.own {
            self.browser.close().await;
        }
    }
}

/// Makes the website better, or finds out that it cannot. `config` is from `load_config` or `complete`.
pub async fn improve(config: &Config, o: Options) -> Result<Outcome> {
    let t0 = Instant::now();
    let crew = Crew::open(config, &o).await?;
    let (pictures, own) = match o.pictures {
        Pictures::Auto => (painter().await, true),
        Pictures::None => (None, false),
        Pictures::With(browser) => (Some(browser), false),
    };
    let r = rounds(&crew, o.fixes, pictures.as_ref()).await;
    crew.close().await;
    if let Some(chrome) = pictures.filter(|_| own) {
        chrome.close().await;
    }
    r.map(|r| Outcome { ms: js::round(t0.elapsed().as_secs_f64() * 1000.0) as u64, ..r })
}

/// Fixes, and where in the list of all visits the ones are that were made with them
#[derive(Clone)]
struct Attempt {
    fixes: Vec<Fix>,
    visits: Range<usize>,
}

async fn rounds(crew: &Crew, last_time: Vec<Fix>, pictures: Option<&Browser>) -> Result<Outcome> {
    let config = &*crew.app.config;
    let (browser, app) = (&crew.browser, &crew.app);
    let every: Vec<&Task> = config.tasks.iter().collect();
    let open: Vec<&Task> = config.tasks.iter().filter(|t| !t.hold).collect();
    let goals: Goals = open.iter().map(|t| (t.name.clone(), t.goal.clone())).collect();
    // Pages from tasks the fixer may know about, and pages from the others. The others are only used for the safety checks.
    let (states, hidden) = (Arc::new(States::new()), Arc::new(States::new()));
    let keep = |t: &Task| Some(if t.hold { &hidden } else { &states }.clone());
    let tries = config.tries;

    crew.fair(&config.tasks).await?;
    let before = crew.tour(Tour { states: &keep, ..Tour::new("before", &every, tries) }).await?;
    // Everything the fixer may know about, one tour after the other
    let mut seen: Vec<Visit> = before.iter().filter(|v| goals.contains_key(&v.task)).cloned().collect();
    let mut now = Attempt { fixes: Vec::new(), visits: 0..seen.len() };
    let mut best = now.clone();
    if !last_time.is_empty() {
        let visits =
            crew.tour(Tour { fixes: &last_time, states: &keep, ..Tour::new("with the fixes from last time", &open, tries) }).await?;
        now = Attempt { fixes: last_time, visits: seen.len()..seen.len() + visits.len() };
        seen.extend(visits);
        if better(&seen[now.visits.clone()], &seen[best.visits.clone()]) {
            best = now.clone();
        }
    }

    let mut proofs: Vec<Proof> = Vec::new();
    let mut rounds: Vec<Round> = Vec::new();
    let mut dropped: Vec<Dropped> = Vec::new();
    for r in 1..=config.rounds {
        let visits = &seen[now.visits.clone()];
        if visits.iter().all(|v| v.ok && (r > 1 || snags_of(v).is_empty())) {
            break;
        }
        if crew.broke() {
            crew.tell(Event::Note(format!("No more rounds: more than ${} are spent.", js::number(config.max_cost))));
            break;
        }
        crew.tell(Event::Probing { pages: states.len() });
        let o = Probe { known: &proofs, live: config.live, parallel: config.parallel, ..Probe::new(browser, app, &states, &seen) };
        let more = probe(o).await?;
        proofs.extend(more);
        crew.tell(Event::Probed { controls: proofs.len() });
        let w = write(Write {
            browser,
            pictures,
            pages: &states.all(),
            visits,
            goals: &goals,
            proofs: &proofs,
            fixes: &now.fixes,
            ai: &*crew.fixer,
            checker: &*crew.judge,
            tries: 2,
            on: crew.on.clone(),
            signal: crew.signal.clone(),
        })
        .await?;
        crew.pay(w.spent);
        dropped.extend(w.dropped);
        if w.fixes.is_empty() || (w.fixes.len() == now.fixes.len() && w.fixes.iter().zip(&now.fixes).all(|(a, b)| same(a, b))) {
            crew.tell(Event::Note("The fixer has no better idea.".into()));
            break;
        }
        let phase = format!("round {r}");
        let visits = crew.tour(Tour { fixes: &w.fixes, states: &keep, ..Tour::new(&phase, &open, tries) }).await?;
        now = Attempt { fixes: w.fixes, visits: seen.len()..seen.len() + visits.len() };
        let kept = better(&visits, &seen[best.visits.clone()]);
        if kept {
            best = now.clone();
        }
        let (ok, steps) = (visits.iter().filter(|v| v.ok).count(), visits.iter().map(|v| v.steps).sum());
        rounds.push(Round { ok, tries: visits.len(), steps, fixes: now.fixes.len(), kept });
        seen.extend(visits);
        crew.tell(Event::Round { round: r, kept, fixes: now.fixes.len() });
    }

    // The fixer did not know the pages of the held out tasks. The two promises have to be true there as well.
    let mut fixes = best.fixes;
    let pages = typical([states.all(), hidden.all()].concat());
    let mut axe = Axe::default();
    for _ in 0..3 {
        let (seen_by, broken) = tokio::try_join!(same_look(browser, &pages, &fixes, pictures), rules(browser, &pages, &fixes))?;
        axe = broken.axe;
        let bad: IndexMap<usize, String> = seen_by.into_iter().chain(broken.notes).map(|n| (n.fix, n.text)).collect();
        if bad.is_empty() {
            break;
        }
        dropped.extend(bad.iter().map(|(&k, why)| Dropped { fix: fixes[k].clone(), why: why.clone() }));
        let mut k = 0..;
        fixes.retain(|_| !k.next().is_some_and(|k| bad.contains_key(&k)));
    }
    let safe = Safe { pages: pages.len(), pictures: pictures.is_some(), axe };
    crew.tell(Event::Safe { pages: safe.pages, pictures: safe.pictures, axe });

    // New visitors for the final numbers. They did not take part in choosing the fixes, so they cannot flatter them.
    let after =
        if fixes.is_empty() { before.clone() } else { crew.tour(Tour { fixes: &fixes, ..Tour::new("after", &every, tries) }).await? };
    let mut also = Vec::new();
    for model in &config.also {
        if fixes.is_empty() || crew.broke() {
            break;
        }
        let (first, then) = (format!("before, {model}"), format!("after, {model}"));
        let b = crew.tour(Tour { model: Some(model), ..Tour::new(&first, &every, tries) }).await?;
        let a = crew.tour(Tour { model: Some(model), fixes: &fixes, ..Tour::new(&then, &every, tries) }).await?;
        let all = against(&b, &a);
        also.push(Also { model: model.clone(), before: b, after: a, all });
    }
    let held: HashSet<&str> = config.tasks.iter().filter(|t| t.hold).map(|t| t.name.as_str()).collect();
    let only = |list: &[Visit]| -> Vec<Visit> { list.iter().filter(|v| held.contains(v.task.as_str())).cloned().collect() };
    let first = |i: usize, d: &Dropped| dropped.iter().position(|x| same(&x.fix, &d.fix)) == Some(i);
    let gone = dropped.iter().enumerate().filter(|(i, d)| !fixes.iter().any(|f| same(f, &d.fix)) && first(*i, d));
    let gone = gone.map(|(_, d)| d.clone()).collect();
    let (left, named) = named(browser, &pages, &fixes, &after).await?;
    Ok(Outcome {
        date: iso(SystemTime::now()),
        site: config.site.clone(),
        models: Models { visitor: crew.model.clone(), fixer: crew.fixer.model().into(), judge: crew.judge.model().into() },
        tasks: config.tasks.clone(),
        fixes,
        left,
        named,
        dropped: gone,
        all: against(&before, &after),
        hold: (!held.is_empty()).then(|| against(&only(&before), &only(&after))),
        rounds,
        places: places(&before),
        before,
        after,
        proofs,
        safe,
        also,
        spent: crew.spent(),
        ms: 0,
        lost: IndexMap::new(),
    })
}

/// Only tries, with the fixes there are. For looking after a website once it works.
///
/// An AI sometimes fails for no reason. So what goes wrong is tried again, as often as "tries" says,
/// and only what never works counts as broken. `bare`: without the fixes, but measured against the same proof.
pub async fn check(config: &Config, patch: &Patch, bare: bool, o: Options) -> Result<Check> {
    let crew = Crew::open(config, &o).await?;
    let r = tried(&crew, patch, if bare { &[] } else { &patch.fixes }).await;
    crew.close().await;
    r
}

async fn tried(crew: &Crew, patch: &Patch, fixes: &[Fix]) -> Result<Check> {
    let config = &*crew.app.config;
    let states = Arc::new(States::new());
    let mut visits: Vec<Visit> = Vec::new();
    crew.fair(&config.tasks).await?;
    let mut left: Vec<&Task> = config.tasks.iter().collect();
    for n in 1..=config.tries {
        if left.is_empty() {
            break;
        }
        let phase = match n {
            1 if fixes.is_empty() => "without fixes",
            1 => "with the fixes",
            _ => "once more",
        };
        let more = crew.tour(Tour { fixes, states: &|_| Some(states.clone()), ..Tour::new(phase, &left, 1) }).await?;
        visits.extend(more);
        left.retain(|t| !visits.iter().any(|v| v.task == t.name && v.ok));
    }
    let proof = patch.proof.as_ref();
    let one = |t: &Task| {
        let mine: Vec<&Visit> = visits.iter().filter(|v| v.task == t.name).collect();
        let ok = mine.iter().any(|v| v.ok);
        let last = mine.last();
        let lost = proof.and_then(|p| p.lost.get(&t.name)).filter(|w| !w.is_empty());
        let was = lost.or_else(|| proof.and_then(|p| p.tasks.get(&t.name)).map(|w| &w[1])).cloned().unwrap_or_default();
        // It worked in at least half of the tries.
        let good = was.split_once('/').and_then(|(good, of)| Some(good.parse::<f64>().ok()? * 2.0 >= of.parse().ok()?));
        Tried {
            task: t.name.clone(),
            hold: t.hold,
            tries: mine.iter().map(|v| v.ok).collect(),
            ok,
            steps: last.map_or(0, |v| v.steps),
            why: last.filter(|_| !ok).map_or_else(String::new, |v| v.why.clone()),
            lost: !ok && (was.is_empty() || good == Some(true)),
            was,
        }
    };
    let tasks: Vec<Tried> = config.tasks.iter().map(one).collect();
    // A page has changed when a fix finds nothing there, and more things have no name than at the time of the fixes.
    // Only the first of the two is true for a list that happens to be empty. All this can be seen without an AI.
    let pages = typical(states.all());
    let mut stale = Vec::new();
    if !fixes.is_empty() && !pages.is_empty() {
        let r = review(&crew.browser, &pages, fixes, &Goals::new()).await?;
        let known = |kind: &str| proof.and_then(|p| p.left.get(kind)).copied().unwrap_or(0);
        for (fix, _) in fixes.iter().zip(&r.hits).filter(|(f, hits)| **hits == 0 && f.on() != "*") {
            let new = |p: &&Arc<State>| fits(fix.on(), &p.path) && r.left.get(&p.kind).copied().unwrap_or(0) > known(&p.kind);
            if let Some(page) = pages.iter().find(new) {
                stale.push(Stale { fix: fix.clone(), page: page.path.clone() });
            }
        }
    }
    let rate = if tasks.is_empty() { 1.0 } else { tasks.iter().filter(|t| t.ok).count() as f64 / tasks.len() as f64 };
    Ok(Check { tasks, stale, rate, visits, spent: crew.spent(), model: crew.model.clone() })
}

#[cfg(test)]
#[path = "../tests/golden/improve.rs"]
mod golden;

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn time_looks_like_javascript() {
        let at = |ms| iso(UNIX_EPOCH + Duration::from_millis(ms));
        assert_eq!(at(0), "1970-01-01T00:00:00.000Z");
        assert_eq!(at(951_782_400_123), "2000-02-29T00:00:00.123Z");
        assert_eq!(at(1_798_675_200_000), "2026-12-31T00:00:00.000Z");
        assert_eq!(at(4_107_542_399_999), "2100-02-28T23:59:59.999Z");
        assert_eq!(at(4_107_542_400_000), "2100-03-01T00:00:00.000Z");
    }
}
