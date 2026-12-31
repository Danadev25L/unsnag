//! What version 1 has written down, and what is equal to it. Part of the tests of what is private in `fix`, `improve` and `init`.
//!
//! `make.mjs`, next to the lines, ran version 1 over kept pages, visits and answers and wrote down what came out,
//! one JSON line for every result. Here version 2 gets the same, and every result is compared as a text.
//!
//! ```text
//! UNSNAG_GOLDEN=<folder with the lines> UNSNAG_DATA=<folder with the kept visits> cargo test --lib golden -- --ignored --nocapture
//! ```

use crate::json;
use crate::states::State;
use crate::visit::Visit;
use pacenote::engine::{Browser, Engine, Launch};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

fn folder(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("say in {name} where the files are")))
}

/// The lines about these things
pub fn lines(file: &str, what: &[&str]) -> Vec<Value> {
    let all = std::fs::read_to_string(folder("UNSNAG_GOLDEN").join(file)).expect("the lines");
    let all = all.lines().map(|l| json::parse(l).expect("JSON"));
    all.filter(|l| l["what"].as_str().is_some_and(|w| what.contains(&w))).collect()
}

pub fn to<T: DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e} in {}", json::text(v).chars().take(300).collect::<String>()))
}

/// What visitors have seen and done in one of the kept files
pub struct Kept {
    pub states: Vec<Arc<State>>,
    pub visits: Vec<Visit>,
}

/// The kept files, each read once
#[derive(Default)]
pub struct Files(HashMap<String, Kept>);

impl Files {
    pub fn get(&mut self, name: &Value) -> &Kept {
        let name = name.as_str().expect("the name of a file");
        self.0.entry(name.into()).or_insert_with(|| {
            let all = json::parse(&std::fs::read_to_string(folder("UNSNAG_DATA").join(name)).expect("a kept file")).expect("JSON");
            Kept { states: to::<Vec<State>>(&all["states"]).into_iter().map(Arc::new).collect(), visits: to(&all["visits"]) }
        })
    }

    /// The pages with these numbers
    pub fn pages(&mut self, name: &Value, at: &Value) -> Vec<Arc<State>> {
        let states = &self.get(name).states;
        to::<Vec<usize>>(at).into_iter().map(|i| states[i].clone()).collect()
    }
}

/// Lightpanda, as in version 1 when the lines were made
pub async fn browser() -> Browser {
    Browser::launch(Launch { browser: Some(Engine::Lightpanda), ..Launch::default() }).await.expect("a browser")
}

/// Counts what is equal, and shows the first differences.
#[derive(Default)]
pub struct Count(BTreeMap<String, (usize, usize)>);

impl Count {
    pub fn check(&mut self, what: &str, version_1: &impl Serialize, version_2: &impl Serialize) {
        let (a, b) = (json::text(version_1), json::text(version_2));
        let (same, all) = self.0.entry(what.into()).or_default();
        *all += 1;
        if a == b {
            *same += 1;
        } else if *all - *same <= 3 {
            let at = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
            let near = |s: &str| String::from_utf8_lossy(&s.as_bytes()[at.saturating_sub(120)..(at + 200).min(s.len())]).into_owned();
            println!("{what} is different at {at}:\n  version 1: {}\n  version 2: {}", near(&a), near(&b));
        }
    }

    /// Fails if anything was different, or if there was nothing to compare.
    pub fn done(self) {
        for (what, (same, all)) in &self.0 {
            println!("{what}: {same} of {all} equal");
        }
        assert!(!self.0.is_empty() && self.0.values().all(|(same, all)| same == all));
    }
}
