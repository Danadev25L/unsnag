//! Does version 2 read, show and write tasks like version 1? How to run it stands in `lines.rs`.

use super::*;
use crate::fix::lines::{Count, lines, to};

#[test]
#[ignore = "needs the lines of version 1"]
fn tasks_from_an_ai() {
    let mut n = Count::default();
    for l in lines("pure.jsonl", &["clean", "written"]) {
        if l["what"] == "clean" {
            let task = clean(&l["in"]);
            n.check("clean", &l["out"], &task);
            n.check("full", &l["full"], &full(&task));
        } else {
            let settings = l["settings"].as_object().cloned().unwrap_or_default();
            n.check("written", &l["out"], &written(&settings, &to::<Vec<Value>>(&l["tasks"])));
        }
    }
    for l in lines("pages.jsonl", &["states"]) {
        let seen: Vec<Seen<Value>> = to(&l["in"]);
        let seen: Vec<Seen<Sight>> = seen
            .into_iter()
            .map(|s| Seen { path: s.path, kind: s.kind, title: s.title, out: Sight { text: to(&s.out["text"]), list: to(&s.out["list"]) } })
            .collect();
        n.check("states", &l["out"], &states(&seen));
    }
    n.done();
}
