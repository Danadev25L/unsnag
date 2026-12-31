//! Is it really better, or was it luck? An AI does not do the same thing every time,
//! so a few tries more or less can be chance.

use crate::visit::Visit;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// How a task went, try by try
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tries {
    pub task: String,
    pub before: Vec<bool>,
    pub after: Vec<bool>,
}

/// A list of visits in numbers
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Numbers {
    pub tries: usize,
    pub ok: usize,
    /// between 0 and 1
    pub rate: f64,
    pub steps: usize,
    #[serde(rename = "in")]
    pub input: u64,
    #[serde(rename = "out")]
    pub output: u64,
    /// US dollars
    pub cost: f64,
}

/// Before and after side by side
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Compared {
    pub before: Numbers,
    pub after: Numbers,
    pub chance: f64,
    pub tasks: Vec<Tries>,
}

/// ln(n!) for every n up to `max`
fn factorials(max: usize) -> Vec<f64> {
    let mut f = vec![0.0];
    for n in 1..=max {
        f.push(f[n - 1] + (n as f64).ln());
    }
    f
}

/// How likely is a result this good if the fixes do nothing at all? For every task the tries before and
/// after are thought to be shuffled (an exact permutation test within tasks). No assumption about how
/// hard the tasks are is needed.
///
/// Returns a number between 0 and 1. Below 0.05 one usually speaks of a real difference.
pub fn chance(tasks: &[Tries]) -> f64 {
    let most = tasks.iter().map(|t| t.before.len() + t.after.len()).max().unwrap_or(0);
    let fact = factorials(most);
    let choose = |n: usize, k: usize| fact[n] - fact[k] - fact[n - k];
    let yes = |l: &[bool]| l.iter().filter(|ok| **ok).count();
    let mut dist = vec![1.0];
    let mut got = 0;
    for t in tasks {
        let (n, m) = (t.before.len(), t.after.len());
        let ok = yes(&t.before) + yes(&t.after);
        got += yes(&t.after);
        let mut next = vec![0.0; dist.len() + m];
        for k in ok.saturating_sub(n)..=m.min(ok) {
            let p = (choose(ok, k) + choose(n + m - ok, m - k) - choose(n + m, m)).exp();
            for (i, d) in dist.iter().enumerate() {
                next[i + k] += d * p;
            }
        }
        dist = next;
    }
    // A sum of nothing is -0.0 in Rust.
    dist[got..].iter().fold(0.0, |a, x| a + x).min(1.0)
}

/// The numbers of a list of visits.
pub fn numbers<'a>(visits: impl IntoIterator<Item = &'a Visit>) -> Numbers {
    let mut r = Numbers::default();
    for v in visits {
        r.tries += 1;
        r.ok += usize::from(v.ok);
        r.steps += v.steps;
        r.input += v.spent.input;
        r.output += v.spent.output;
        r.cost += v.spent.cost;
    }
    if r.tries > 0 {
        r.rate = r.ok as f64 / r.tries as f64;
    }
    r
}

/// Before and after side by side, for all tasks or some of them.
pub fn compare(before: &[&Visit], after: &[&Visit]) -> Compared {
    let mut tasks: IndexMap<&str, Tries> = IndexMap::new();
    for (k, v) in before.iter().map(|v| (0, v)).chain(after.iter().map(|v| (1, v))) {
        let t = tasks.entry(&v.task).or_insert_with(|| Tries { task: v.task.clone(), ..Tries::default() });
        if k == 0 { t.before.push(v.ok) } else { t.after.push(v.ok) }
    }
    let tasks: Vec<Tries> = tasks.into_values().collect();
    Compared { before: numbers(before.iter().copied()), after: numbers(after.iter().copied()), chance: chance(&tasks), tasks }
}
