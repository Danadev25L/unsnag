//! Does version 2 choose, judge and ask the same as version 1? How to run it stands in `lines.rs`.

use super::lines::{Count, Files, browser, lines, to};
use super::*;
use crate::improve;
use crate::safe::painter;
use futures_util::future::BoxFuture;
use pacenote::ai::Answer;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicUsize, Ordering};

fn take<T: Clone>(all: &[T], at: &Value) -> Vec<T> {
    to::<Vec<usize>>(at).into_iter().map(|i| all[i].clone()).collect()
}

#[test]
#[ignore = "needs the lines of version 1"]
fn choosing_and_merging() {
    let (mut files, mut n) = (Files::default(), Count::default());
    for l in lines("pure.jsonl", &["features", "choose", "lessons", "leak", "unlike", "renewed"]) {
        let what = l["what"].as_str().unwrap_or_default();
        match what {
            "features" => {
                let all: BTreeSet<String> = to(&l["out"]);
                let mine: BTreeSet<String> = features(&files.pages(&l["file"], &json!([l["i"]]))[0].html).into_iter().collect();
                n.check(what, &all, &mine);
            }
            "choose" => {
                let states = files.get(&l["file"]).states.clone();
                let mine = choose(&take(&states, &l["take"]), to(&l["count"]));
                let at: Vec<_> = mine.iter().map(|s| states.iter().position(|x| Arc::ptr_eq(x, s))).collect();
                n.check(what, &l["out"], &at);
            }
            "lessons" => {
                let visits = take(&files.get(&l["file"]).visits, &l["take"]);
                n.check(what, &l["out"], &lessons(&visits, &to(&l["goals"]), to(&l["max"])));
            }
            "leak" => {
                let pages = files.pages(&l["file"], &l["take"]);
                n.check(what, &l["out"], &leak(&to(&l["fix"]), &to(&l["goals"]), &pages));
            }
            "unlike" => {
                let all: Vec<Sample> = to(&l["in"]);
                let mine = unlike(all.clone());
                let theirs: Vec<Sample> = take(&all, &l["out"]);
                n.check(what, &theirs, &mine);
            }
            _ => {
                let mine = renewed(&to::<Vec<Fix>>(&l["fixes"]), &to::<Vec<Value>>(&l["answers"]));
                n.check(what, &to::<Vec<Fix>>(&l["out"]), &mine);
                n.check("what is wrong with them", &l["problems"], &mine.iter().map(Fix::problem).collect::<Vec<_>>());
            }
        }
    }
    n.done();
}

/// Has its answers ready, and keeps the questions.
struct Ready<'a> {
    who: &'a str,
    answers: Vec<Value>,
    next: AtomicUsize,
    asked: &'a Mutex<Vec<Value>>,
}

impl Ai for Ready<'_> {
    fn model(&self) -> &str {
        self.who
    }

    fn ask(&self, q: Question) -> BoxFuture<'_, Result<Answer>> {
        self.asked.lock().expect("no test has failed").push(json!([self.who, q.system, q.text, q.schema, q.effort, q.max]));
        let json = self.answers.get(self.next.fetch_add(1, Ordering::Relaxed)).cloned().or_else(|| Some(json!({})));
        Box::pin(async move { Ok(Answer { json, input: 7, output: 3, cost: 0.25, ..Default::default() }) })
    }
}

/// An event the way version 1 tells it
fn told(e: Event) -> Value {
    match e {
        Event::Writing { pages } => json!(["writing", { "pages": pages }]),
        Event::Checked { fixes, notes, open } => json!(["checked", { "fixes": fixes, "notes": notes, "open": open }]),
        Event::Repairing { notes } => json!(["repairing", { "notes": notes }]),
        e => json!([format!("{e:?}")]),
    }
}

/// Questions to different AIs are asked at the same time, so only the order for each of them counts.
fn sorted(asked: &Value) -> Vec<Value> {
    let mut all: Vec<Value> = to(asked);
    all.sort_by_key(|q| q[0].as_str().map(String::from));
    all
}

#[tokio::test]
#[ignore = "needs the lines of version 1"]
async fn reviewing_and_safety() {
    let (mut files, mut n, b) = (Files::default(), Count::default(), browser().await);
    for l in lines("pages.jsonl", &["review", "truth", "look", "rules"]) {
        let what = l["what"].as_str().unwrap_or_default();
        let pages = if what == "truth" { Vec::new() } else { files.pages(&l["file"], &l["pages"]) };
        let fixes: Vec<Fix> = if what == "truth" { Vec::new() } else { to(&l["fixes"]) };
        match what {
            "review" => {
                let r = review(&b, &pages, &fixes, &to(&l["goals"])).await.expect("a review");
                n.check("review: notes", &l["out"]["notes"], &r.notes);
                n.check("review: samples", &l["out"]["samples"], &r.samples);
                n.check(
                    "review: the rest",
                    &json!([l["out"]["hits"], l["out"]["left"], l["out"]["open"]]),
                    &json!([r.hits, r.left, r.open]),
                );
            }
            "truth" => {
                let asked = Mutex::default();
                let ai = Ready { who: "checker", answers: vec![json!({ "wrong": l["wrong"] })], next: AtomicUsize::new(0), asked: &asked };
                let samples: Vec<Sample> = to(&l["samples"]);
                let notes = truth(&ai, &samples, &to::<Vec<Proof>>(&l["proofs"]), &Purse::default()).await.expect("notes");
                let question = asked.into_inner().expect("no test has failed").first().map_or(json!(""), |q| q[2].clone());
                n.check("truth: the question", &l["asked"], &question);
                n.check("truth: the notes", &l["out"], &notes);
            }
            "look" => n.check(what, &l["out"], &same_look(&b, &pages, &fixes, None).await.expect("a look")),
            _ => {
                let r = rules(&b, &pages, &fixes).await.expect("the rules");
                n.check(what, &l["out"], &json!({ "notes": r.notes, "axe": r.axe }));
            }
        }
    }
    b.close().await;
    n.done();
}

/// Dot by dot. The text of a picture that cannot be loaded is the one thing that only this shows.
#[tokio::test]
#[ignore = "needs the lines of version 1, and Chrome"]
async fn pictures() {
    let (mut files, mut n, b) = (Files::default(), Count::default(), browser().await);
    let chrome = painter().await.expect("Chrome");
    for l in lines("pictures.jsonl", &["pictures"]) {
        let pages = match l["states"].as_array() {
            Some(all) => all.iter().map(|s| Arc::new(to(s))).collect(),
            None => files.pages(&l["file"], &l["pages"]),
        };
        let out = same_look(&b, &pages, &to::<Vec<Fix>>(&l["fixes"]), Some(&chrome)).await.expect("a look");
        n.check("pictures", &l["out"], &out);
    }
    chrome.close().await;
    b.close().await;
    n.done();
}

#[tokio::test]
#[ignore = "needs the lines of version 1"]
async fn writing() {
    let (mut files, mut n, b) = (Files::default(), Count::default(), browser().await);
    for l in lines("pages.jsonl", &["write"]) {
        let (asked, events) = (Mutex::default(), Arc::new(Mutex::new(Vec::new())));
        let ready = |who, key: &str| Ready { who, answers: to(&l[key]), next: AtomicUsize::new(0), asked: &asked };
        let on: improve::On = Arc::new({
            let events = events.clone();
            move |e| events.lock().expect("no test has failed").push(told(e))
        });
        let r = write(Write {
            browser: &b,
            pictures: None,
            pages: &files.pages(&l["file"], &l["pages"]),
            visits: &take(&files.get(&l["file"]).visits, &l["visits"]),
            goals: &to(&l["goals"]),
            proofs: &to::<Vec<Proof>>(&l["proofs"]),
            fixes: &to::<Vec<Fix>>(&l["fixes"]),
            ai: &ready("fixer", "answers"),
            checker: &ready("checker", "lies"),
            tries: 2,
            on: Some(on),
            signal: None,
        })
        .await
        .expect("a patch");
        let (theirs, mine) = (sorted(&l["asked"]), sorted(&json!(*asked.lock().expect("no test has failed"))));
        n.check("write: how many questions", &theirs.len(), &mine.len());
        for (a, b) in theirs.iter().zip(&mine) {
            n.check("write: a question", a, b);
        }
        n.check("write: the events", &l["events"], &*events.lock().expect("no test has failed"));
        let fixes = |x: &Value| to::<Vec<Fix>>(x);
        n.check("write: the fixes", &fixes(&l["out"]["fixes"]), &r.fixes);
        n.check("write: what is dropped", &to::<Vec<Dropped>>(&l["out"]["dropped"]), &r.dropped);
        n.check("write: axe and costs", &json!([l["out"]["axe"], l["out"]["spent"]]), &json!([r.axe, r.spent]));
    }
    b.close().await;
    n.done();
}
