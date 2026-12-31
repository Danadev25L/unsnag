//! Does version 2 say the same about visits and pages as version 1?
//!
//! `make.mjs`, next to the lines, ran version 1 over kept visits, kept pages and the demo shop and wrote down what came
//! out, one JSON line for every answer. Here version 2 gets the same, and every answer is compared as a text.
//!
//! ```text
//! UNSNAG_GOLDEN=<folder with the lines> UNSNAG_DATA=<folder with the kept visits> \
//!   cargo test --test golden_visitors -- --ignored --nocapture
//! ```

mod site;

use pacenote::{Snap, js};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use unsnag::app::App;
use unsnag::config::{Task, complete};
use unsnag::json::{parse, text};
use unsnag::probe::{Probe, Proof, changes, probe, proof_text, ways};
use unsnag::scan::{Seen, Walk, look, tally};
use unsnag::snags::{Place, places, snags_of, story};
use unsnag::states::{Frozen, State, States};
use unsnag::stats::{Compared, Tries, chance, compare, numbers};
use unsnag::view::{Thing, VISITOR, size, things, view};
use unsnag::visit::{Errand, Visit, visit};
use unsnag::{inside, judge};

fn folder(name: &str) -> PathBuf {
    PathBuf::from(std::env::var(name).unwrap_or_else(|_| panic!("say in {name} where the files are")))
}

fn lines(name: &str) -> Vec<Value> {
    let all = std::fs::read_to_string(folder("UNSNAG_GOLDEN").join(name)).expect("the lines");
    all.lines().map(|l| parse(l).expect("JSON")).collect()
}

fn to<T: serde::de::DeserializeOwned>(v: &Value) -> T {
    serde_json::from_value(v.clone()).unwrap_or_else(|e| panic!("{e} in {}", text(v).chars().take(300).collect::<String>()))
}

/// The kept files, each read once
#[derive(Default)]
struct Files(HashMap<String, Value>);

impl Files {
    fn get(&mut self, name: &Value) -> &Value {
        let name = name.as_str().expect("the name of a file");
        self.0.entry(name.into()).or_insert_with(|| {
            let all = std::fs::read_to_string(folder("UNSNAG_DATA").join(name)).expect("a kept file");
            parse(&all).expect("JSON")
        })
    }
}

/// Counts what is equal, and shows the first differences.
#[derive(Default)]
struct Count {
    /// equal to the last sign, equal but for the last digits, all
    all: BTreeMap<String, (usize, usize, usize)>,
}

/// The two languages work out logarithms a little differently.
fn close(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() <= 1e-9,
        _ => match (a, b) {
            (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| close(x, y)),
            (Value::Object(x), Value::Object(y)) => x.len() == y.len() && x.iter().zip(y).all(|((k, x), (l, y))| k == l && close(x, y)),
            _ => a == b,
        },
    }
}

impl Count {
    fn check(&mut self, what: &str, at: &str, new: &impl Serialize, old: &Value) {
        let (new, old) = (text(new), text(old));
        let n = self.all.entry(what.into()).or_default();
        n.2 += 1;
        if new == old {
            n.0 += 1;
        } else if close(&parse(&new).expect("JSON"), &parse(&old).expect("JSON")) {
            n.1 += 1;
        } else if n.2 - n.0 - n.1 <= 3 {
            let from = new.bytes().zip(old.bytes()).take_while(|(a, b)| a == b).count();
            let part = |s: &str| String::from_utf8_lossy(&s.as_bytes()[from.saturating_sub(80)..(from + 160).min(s.len())]).into_owned();
            println!("{what} {at}, from sign {from} on\n   now {}\n   was {}", part(&new), part(&old));
        }
    }

    /// One comparison for every entry of a list
    fn each<T: Serialize>(&mut self, what: &str, at: &str, new: &[T], old: &Value) {
        let old = old.as_array().expect("a list");
        assert_eq!(new.len(), old.len(), "{what} {at}");
        for (k, (new, old)) in new.iter().zip(old).enumerate() {
            self.check(what, &format!("{at} {k}"), new, old);
        }
    }

    fn done(self) {
        let mut bad = 0;
        for (what, (same, close, all)) in &self.all {
            println!(
                "{what}: {same} of {all} equal{}",
                if *close > 0 { format!(", {close} more but for the last digits") } else { String::new() }
            );
            bad += all - same - close;
        }
        assert_eq!(bad, 0, "lines are different");
    }
}

/// What was written by an older version lacks some keys. Only those that it has are compared.
fn known(new: Value, old: &Value) -> Value {
    match (new, old) {
        (Value::Object(new), Value::Object(old)) => {
            Value::Object(new.into_iter().filter_map(|(k, v)| old.get(&k).map(|o| (k.clone(), known(v, o)))).collect::<Map<_, _>>())
        }
        (Value::Array(new), Value::Array(old)) => Value::Array(new.into_iter().zip(old).map(|(v, o)| known(v, o)).collect()),
        (new, _) => new,
    }
}

fn again<T: serde::de::DeserializeOwned + Serialize>(old: &Value) -> Value {
    known(parse(&text(&to::<T>(old))).expect("JSON"), old)
}

/// Without everything that says nothing, such as `false`, and with the keys of everything inside in the order of the alphabet.
/// `acts` and `trace` belong to pacenote, which leaves out what is not set.
fn plain(v: &Value) -> Value {
    match v {
        Value::Object(all) => {
            let said: BTreeMap<&String, Value> = all.iter().map(|(k, v)| (k, plain(v))).filter(|(_, v)| !is_nothing(v)).collect();
            json!(said)
        }
        Value::Array(all) => Value::Array(all.iter().map(plain).collect()),
        _ => v.clone(),
    }
}

fn is_nothing(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_f64() == Some(0.0),
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
    }
}

/// The names of all keys, in their order
fn keys(v: &Value) -> Vec<String> {
    v.as_object().into_iter().flatten().map(|(k, _)| k.clone()).collect()
}

#[test]
#[ignore = "needs the lines of version 1"]
fn visits_are_told_the_same_way() {
    let (mut files, mut count) = (Files::default(), Count::default());
    for l in lines("visits.jsonl") {
        let (what, out) = (l["what"].as_str().expect("what it is"), &l["out"]);
        let at = format!("{} {}", l["file"].as_str().unwrap_or_default(), l["key"].as_str().unwrap_or_default());
        let mut list = |key: &Value| {
            let all = files.get(&l["file"]);
            if key == "" { all.clone() } else { all[key.as_str().expect("a key")].clone() }
        };
        match what {
            "snags" => {
                let all = list(&l["key"]);
                let visits: Vec<Visit> = to(&all);
                count.each(what, &at, &visits.iter().map(snags_of).collect::<Vec<_>>(), out);
                for (k, old) in all.as_array().expect("a list").iter().enumerate() {
                    let new = again::<Visit>(old);
                    count.check("visit, read and written again", &format!("{at} {k}"), &plain(&new), &plain(old));
                    count.check("visit, its keys", &format!("{at} {k}"), &keys(&new), &json!(keys(old)));
                    count.check("visit, the keys of a turn", &format!("{at} {k}"), &keys(&new["turns"][0]), &json!(keys(&old["turns"][0])));
                }
            }
            "places" => count.each(what, &at, &places(&to::<Vec<Visit>>(&list(&l["key"]))), out),
            "numbers" => count.check(what, &at, &numbers(&to::<Vec<Visit>>(&list(&l["key"]))), out),
            "story" => {
                let goal = |v: &Visit| if v.trace.goal.is_empty() { "the goal".into() } else { v.trace.goal.clone() };
                let visits: Vec<Visit> = to(&list(&l["key"]));
                count.each(what, &at, &visits.iter().map(|v| story(v, &goal(v))).collect::<Vec<_>>(), out);
            }
            "ways" => {
                let all = ways(&to::<Vec<Visit>>(&list(&l["key"])));
                let old = out.as_array().expect("a list");
                assert_eq!(all.len(), old.len(), "{at}");
                for ((id, way), old) in all.into_iter().zip(old) {
                    let new = parse(&text(&json!([id, { "start": way.start, "acts": way.acts }]))).expect("JSON");
                    count.check(what, &at, &plain(&known(new, old)), &plain(old));
                }
            }
            "some" => {
                let all: Vec<Visit> = to(&list(&l["key"]));
                let some: Vec<Visit> = to::<Vec<usize>>(&l["take"]).into_iter().map(|i| all[i].clone()).collect();
                count.check("places of some", &at, &places(&some), &l["places"]);
                count.check("numbers of some", &at, &numbers(&some), &l["numbers"]);
            }
            "compare" => {
                let (before, after): (Vec<Visit>, Vec<Visit>) = (to(&list(&json!("before"))), to(&list(&json!("after"))));
                count.check(what, &at, &compare(&before.iter().collect::<Vec<_>>(), &after.iter().collect::<Vec<_>>()), out);
                for key in ["all", "hold"] {
                    let old = list(&json!(key));
                    count.check("compare, read and written again", &at, &again::<Compared>(&old), &old);
                }
                let old = list(&json!("places"));
                count.each(
                    "place, read and written again",
                    &at,
                    &old.as_array().expect("a list").iter().map(again::<Place>).collect::<Vec<_>>(),
                    &old,
                );
            }
            "proofs" => {
                let all = list(&l["key"]);
                count.each(what, &at, &to::<Vec<Proof>>(&all).iter().map(proof_text).collect::<Vec<_>>(), out);
                count.each(
                    "proof, read and written again",
                    &at,
                    &all.as_array().expect("a list").iter().map(again::<Proof>).collect::<Vec<_>>(),
                    &all,
                );
            }
            "chance" => count.check(what, &text(&l["in"]), &chance(&to::<Vec<Tries>>(&l["in"])), out),
            "exact" => count.check(
                what,
                &text(&l["in"]),
                &judge::exact(&Task::from(json!({ "name": "a", "goal": "b", "done": l["in"] })).done),
                out,
            ),
            "told" => count.check(what, "", &VISITOR, out),
            _ => panic!("{what} is not known"),
        }
    }
    count.done();
}

#[test]
#[ignore = "needs the lines of version 1"]
fn pages_are_shown_the_same_way() {
    let mut count = Count::default();
    for l in lines("pages.jsonl") {
        let (what, out) = (l["what"].as_str().expect("what it is"), &l["out"]);
        let n = |key: &str| l[key].as_u64().unwrap_or_default() as usize;
        match what {
            "view" => count.check(what, &l["part"].to_string(), &view(&to::<Snap>(&l["in"]), n("max"), n("part")), out),
            "tally" => {
                let pages: Vec<Seen<Vec<Thing>>> = to(&l["in"]);
                count.check(what, "", &tally(&pages), out);
            }
            "changes" => {
                let (a, b): (Vec<String>, Vec<String>) = (to(&l["a"]), to(&l["b"]));
                count.check(what, "", &changes(&a, &b, n("max"), n("whole")), out);
            }
            "size" => count.check(what, "", &size(l["in"].as_str().expect("a text")), out),
            _ => {}
        }
    }
    count.done();
}

#[test]
#[ignore = "needs the lines of version 1, and a browser"]
fn pages_are_read_the_same_way() {
    site::run(async {
        let (browser, mut files, mut count) = (site::browser().await, Files::default(), Count::default());
        let mut pages: BTreeMap<String, Vec<Value>> = BTreeMap::new();
        for l in lines("pages.jsonl").into_iter().filter(|l| l["what"] == "page") {
            pages.entry(l["file"].as_str().expect("a file").into()).or_default().push(l);
        }
        for (file, old) in pages {
            let states: Vec<Arc<State>> = to::<Vec<State>>(&files.get(&json!(file))["states"]).into_iter().map(Arc::new).collect();
            let frozen = Frozen::default();
            let read = States::open(
                &browser,
                &states,
                |p, _| async move {
                    let snap = p.index_as(true).await?;
                    Ok((view(&snap, 20_000, 0), things(&p).await?, p.eval_with(inside::LINES, json!([])).await?))
                },
                frozen,
            );
            let (read, trimmed) = tokio::join!(read, States::trimmed(&browser, &states, 14_000, |_| Vec::new()));
            for (k, ((view, things, lines), trimmed)) in read.expect("the pages").into_iter().zip(trimmed.expect("the pages")).enumerate() {
                let at = format!("{file} {k}");
                count.check("view", &at, &view, &old[k]["view"]);
                count.check("things", &at, &things, &old[k]["things"]);
                count.check("lines", &at, &lines, &old[k]["lines"]);
                count.check("trimmed", &at, &trimmed, &old[k]["trimmed"]);
            }
        }
        count.done();
    });
}

/// The visitor of `make.mjs`: presses something else in every step, and says done after five.
fn roams(text: &str) -> String {
    let find = |pattern: &str| js::re(pattern, "").captures(text).map(|c| c[1].to_string()).unwrap_or_default();
    let did = js::re(r"^\d+\. ", "gm").find_iter(text).count();
    let salt: usize = find(r"Roam (\d+)").parse().expect("a number");
    let all: Vec<String> = js::re(r"\[ref=(\d+)\](?: \[cursor=pointer\])", "g").captures_iter(text).map(|c| c[1].to_string()).collect();
    match did {
        5.. => format!("done It was {salt}"),
        0 if salt == 9 => format!("type {} \"MEND10\" enter", find(r"textbox[^\n]*\[ref=(\d+)\]")),
        3 => "scroll down".into(),
        _ => format!("click {}", all[(did * 7 + salt * 5) % all.len()]),
    }
}

/// Every copy of the shop has another port.
fn anywhere(x: &impl Serialize) -> Value {
    let one = js::re(r"(127\.0\.0\.1|localhost):\d+", "g").replace_all(&text(x), "$1:0").into_owned();
    parse(&one).expect("JSON")
}

/// Everything that an AI was asked
fn asked(ai: &site::Scripted) -> Vec<Value> {
    ai.seen().iter().map(|q| anywhere(&json!({ "system": q.system, "text": q.text }))).collect()
}

#[test]
#[ignore = "needs the lines of version 1, a browser and Node"]
fn whole_visits_the_probe_and_a_first_look_are_the_same() {
    site::run(async {
        let (browser, mut count, lines) = (site::browser().await, Count::default(), lines("whole.jsonl"));
        let config = complete(&lines[0]["config"], Path::new("/"), false, "").expect("the config");
        let (fixes, app, states) = (site::fixes(lines[0]["fixes"].clone()), App::new(config), Arc::new(States::new()));
        let mut visits = Vec::new();
        for l in &lines[1..] {
            let out = anywhere(&l["out"]);
            match l["what"].as_str().expect("what it is") {
                "visit" => {
                    let task = app.config.tasks.iter().find(|t| l["task"] == t.name).expect("the task");
                    let (fixed, right) = (l["fixed"] == true, task.name == "roam 0");
                    let ai = site::scripted(|q| json!(roams(&q.text)));
                    let judge = site::scripted(move |_| json!({ "ok": right, "why": "scripted" }));
                    let mut errand = Errand::new(&browser, &app, task, ai.clone(), judge.clone());
                    if fixed {
                        errand.fixes = &fixes;
                    } else {
                        errand.states = Some(states.clone());
                    }
                    let v = visit(errand).await.expect("a visit");
                    let mut new = anywhere(&v);
                    for key in ["ms", "trace"] {
                        new.as_object_mut().expect("a visit").shift_remove(key);
                    }
                    let at = format!("{}, fixed: {fixed}", task.name);
                    count.check("visit", &at, &plain(&new), &plain(&out));
                    count.each("what the visitor is told", &at, &asked(&ai), &anywhere(&l["asked"]));
                    count.each("what the judge is told", &at, &asked(&judge), &anywhere(&l["judged"]));
                    if !fixed {
                        visits.push(v);
                    }
                }
                "states" => count.each("state", "", &states.all().iter().map(|s| anywhere(&**s)).collect::<Vec<_>>(), &out),
                "probe" => {
                    let proofs = probe(Probe::new(&browser, &app, &states, &visits)).await.expect("the probe");
                    count.each("proof", "", &proofs.iter().map(anywhere).collect::<Vec<_>>(), &out);
                }
                "look" => {
                    let copy = app.take().await.expect("a copy");
                    count.check("look", "", &anywhere(&look(&browser, &copy.url, Walk::default()).await.expect("a look")), &out);
                    copy.stop().await;
                }
                what => panic!("{what} is not known"),
            }
        }
        app.close().await;
        count.done();
    });
}
