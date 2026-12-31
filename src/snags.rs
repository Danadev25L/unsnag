//! Where visitors got stuck. This is found without any AI, only from what they did and what came of it.

use crate::patch::kind_of;
use crate::view::path_of;
use crate::visit::Visit;
use indexmap::IndexMap;
use pacenote::trace::Did;
use pacenote::trail::Act;
use pacenote::{Verb, js};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// What can go wrong, in words for people.
pub const SNAGS: [(&str, &str); 8] = [
    ("blind", "pressed it and could see no change"),
    ("missed", "wanted to use something and could not"),
    ("again", "pressed the same thing again and again"),
    ("circles", "came back to the same page again and again"),
    ("lost", "gave up"),
    ("late", "ran out of steps"),
    ("believed", "thought it was done, but it was not"),
    ("unsure", "had done it, but could not tell"),
];

/// One moment in which a visitor got stuck
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snag {
    /// one of `SNAGS`
    pub what: String,
    /// at which look at the page
    pub turn: usize,
    /// path of the page, numbers replaced by *
    pub page: String,
    /// the control it happened with, if there is one
    pub css: String,
    /// what it is called on the page
    pub name: String,
    /// words from its class or its picture, which visitors do not see
    pub hint: String,
    /// what the visitor was told, or what it said
    pub say: String,
}

/// A place where visitors got stuck
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub page: String,
    pub css: String,
    pub name: String,
    pub hint: String,
    /// how often it happened
    pub count: usize,
    /// kind of snag -> how often
    pub what: IndexMap<String, usize>,
    /// in how many visits
    pub visits: usize,
    pub tasks: Vec<String>,
}

/// All moments in which this visitor got stuck.
pub fn snags_of(v: &Visit) -> Vec<Snag> {
    let mut out = Vec::new();
    let mut add = |what: &str, turn: usize, a: Option<&Act>, say: &str| {
        // A control as the fixer will find it in the HTML.
        let p = a.and_then(|a| a.print.clone()).unwrap_or_default();
        let page = kind_of(&path_of(&v.turns[turn].url));
        out.push(Snag { what: what.into(), turn, page, css: p.css, name: p.name, hint: p.hints, say: say.into() });
    };
    let mut pressed: HashMap<(String, Option<&str>), usize> = HashMap::new();
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (i, t) in v.turns.iter().enumerate() {
        let times = seen.entry(&t.state).or_default();
        *times += 1;
        if *times == 4 && !t.state.is_empty() {
            add("circles", i, None, "");
        }
        for d in t.did.iter().filter(|d| !d.ok) {
            add("missed", i, None, &d.say);
        }
        for a in v.acts_of(i).iter().filter(|a| a.cmd.verb == Verb::Click && a.ok) {
            let n = pressed.entry((path_of(&t.url), a.print.as_ref().map(|p| &*p.css))).or_default();
            *n += 1;
            match *n {
                3 => add("again", i, Some(a), ""),
                1 | 2 if a.idle => add("blind", i, Some(a), ""),
                _ => {}
            }
        }
    }
    if !v.ok && !v.turns.is_empty() {
        add(ended(v), v.turns.len() - 1, None, &v.why);
    }
    out
}

/// How a visit ended that did not work
fn ended(v: &Visit) -> &'static str {
    if v.done {
        "unsure"
    } else if v.said == "done" {
        "believed"
    } else if v.why.contains("not finished after") {
        "late"
    } else if v.why.contains("in circles") {
        "circles"
    } else {
        "lost"
    }
}

static NTH: LazyLock<Regex> = LazyLock::new(|| js::re(r":nth-[\w-]+\(\d+\)", "g"));
static COUNTED: LazyLock<Regex> = LazyLock::new(|| js::re(r"(#[\w-]*?)\d+\b", "g"));

/// nth-of-type(3) and nth-of-type(7) are the same kind of place.
fn place(css: &str) -> String {
    COUNTED.replace_all(&NTH.replace_all(css, ""), "$1*").into_owned()
}

/// All snags put together by place, the worst first.
pub fn places(visits: &[Visit]) -> Vec<Place> {
    let mut all: IndexMap<(String, String), (Place, HashSet<usize>)> = IndexMap::new();
    for (k, v) in visits.iter().enumerate() {
        for s in snags_of(v) {
            let css = place(&s.css);
            let (p, who) = all
                .entry((s.page.clone(), css.clone()))
                .or_insert_with(|| (Place { page: s.page, css, name: s.name, hint: s.hint, ..Place::default() }, HashSet::new()));
            p.count += 1;
            *p.what.entry(s.what).or_default() += 1;
            if !p.tasks.contains(&v.task) {
                p.tasks.push(v.task.clone());
            }
            who.insert(k);
            p.visits = who.len();
        }
    }
    let mut all: Vec<Place> = all.into_values().map(|(p, _)| p).collect();
    all.sort_by_key(|p| Reverse((p.visits, p.count)));
    all
}

/// What was done at one look, as lines for `story`.
fn told(v: &Visit, i: usize) -> Vec<String> {
    let t = &v.turns[i];
    let mut acts = v.acts_of(i).iter().peekable();
    let changed = v.turns.get(i + 1).is_some_and(|next| next.state != t.state);
    let line = |d: &Did| {
        let a = d.i.and_then(|i| acts.next_if(|a| a.cmd.i == Some(i)));
        let at = a.and_then(|a| a.print.as_ref()).map_or_else(String::new, |p| {
            if p.hints.is_empty() { format!(" {{{}}}", p.css) } else { format!(" {{{} \"{}\"}}", p.css, p.hints) }
        });
        let only = if d.idle && changed { " (something did change, but it can only be seen with the eyes)" } else { "" };
        format!("on {}: {}{at}{only}", path_of(&t.url), d.say)
    };
    t.did.iter().map(line).collect()
}

/// One try, told in a few lines, for the AI that writes the fixes.
pub fn story(v: &Visit, goal: &str) -> String {
    // The same thing twenty times over is one line.
    let mut short: Vec<(String, usize)> = Vec::new();
    for s in (0..v.turns.len()).flat_map(|i| told(v, i)) {
        let from = short.len().saturating_sub(2);
        match short[from..].iter_mut().rev().find(|l| l.0 == s) {
            Some(l) => l.1 += 1,
            None => short.push((s, 1)),
        }
    }
    if short.len() > 24 {
        let left = short.len() - 22;
        short.splice(14..short.len() - 8, [(format!("… {left} more steps …"), 1)]);
    }
    let lines: Vec<String> = short.iter().map(|(s, n)| if *n > 1 { format!("- {s} ({n} times)") } else { format!("- {s}") }).collect();
    let lines = if lines.is_empty() { "- did nothing".into() } else { lines.join("\n") };
    let end = if v.ok {
        format!("It worked, after {} looks at the page.", v.steps)
    } else if v.done {
        format!("It HAD worked, but the visitor could not tell: {}", v.why)
    } else {
        format!("It failed: {}", v.why)
    };
    format!("WANTED: {goal}\n{lines}\n{end}")
}
