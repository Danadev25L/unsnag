//! Does version 2 say the same about patches, settings, HTML and headers as version 1?
//!
//! `make.mjs`, next to the lines, ran version 1 over everything it found and over thousands of spoiled copies of it.
//! It wrote down what went in and what came out, one JSON line for every answer. Here version 2 gets the same,
//! and every answer is compared as a text.
//!
//! ```text
//! UNSNAG_GOLDEN=<folder with the lines> cargo test --test golden_site -- --ignored --nocapture
//! ```

use pacenote::js;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use unsnag::apply::{Put, lasting, put, tags};
use unsnag::config::{Config, complete};
use unsnag::json::{parse, text};
use unsnag::patch::{Fix, build, checked, fits, fixed_words, kind_of, problem, same, tidy};
use unsnag::proxy::{allow, place};

const THREADS: usize = 4;

/// Long answers were written down as length, checksum and end.
fn short(x: Value) -> Value {
    let all = x.as_str().map_or_else(|| text(&x), String::from);
    let n = js::len(&all);
    if n < 400 {
        return x;
    }
    let sum: String = Sha256::digest(&all).iter().take(8).map(|b| format!("{b:02x}")).collect();
    json!([n, sum, js::slice(&all, n - 60, n)])
}

/// The place of every byte, counted as JavaScript counts
fn units(html: &str) -> Vec<usize> {
    let mut n = 0;
    let mut out = Vec::with_capacity(html.len() + 1);
    for c in html.chars() {
        out.resize(out.len() + c.len_utf8(), n);
        n += c.len_utf16();
    }
    out.push(n);
    out
}

fn tags_of(html: &str) -> Value {
    let at = units(html);
    let tag = |t: unsnag::apply::Tag| {
        let attrs: Vec<_> = t.attrs.iter().map(|a| json!({ "name": a.name, "from": at[a.from], "to": at[a.to] })).collect();
        json!({ "name": t.name, "from": at[t.from], "after": at[t.after], "end": at[t.end], "attrs": attrs })
    };
    tags(html).into_iter().map(tag).collect()
}

fn put_into(html: &str, changes: &Value) -> String {
    let at = units(html);
    let place = |x: &Value| at.partition_point(|n| *n < x.as_u64().expect("a place") as usize);
    let word = |x: &'static str| move |c: &Value| c[x].as_str().expect("a text").to_string();
    let changes = changes.as_array().expect("a list");
    let all: Vec<_> = changes.iter().map(|c| (place(&c["at"]), word("attr")(c), word("now")(c))).collect();
    put(html, &all.iter().map(|(at, attr, now)| Put { at: *at, attr, now }).collect::<Vec<_>>())
}

/// Everything in the settings, with the names of version 1
fn settings(c: &Config) -> Value {
    json!({
        "site": c.site, "front": c.front, "serve": c.serve, "folder": c.folder, "reset": c.reset, "enter": c.enter, "cwd": c.cwd,
        "model": c.model, "fixer": c.fixer, "judge": c.judge, "browser": c.browser.map(|b| b.to_string()).unwrap_or_default(),
        "patch": c.patch, "out": c.out, "live": c.live, "keep": c.keep, "tries": c.tries, "rounds": c.rounds, "steps": c.steps,
        "parallel": c.parallel, "maxCost": c.max_cost, "hosts": c.hosts, "also": c.also, "tasks": c.tasks
    })
}

fn fixes(list: &Value) -> Result<Vec<Fix>, String> {
    checked(&json!({ "unsnag": 1, "fixes": list })).map(|p| p.fixes).map_err(|e| e.to_string())
}

fn one(fix: &Value) -> Result<Fix, String> {
    fixes(&json!([fix])).map(|mut all| all.remove(0))
}

fn answer(name: &str, x: &Value) -> Result<Value, String> {
    let word = |x: &Value| x.as_str().expect("a text").to_string();
    Ok(match name {
        "build" => short(build(&fixes(&x["fixes"])?, x["made"].as_str().unwrap_or_default()).into()),
        "checked" => json!(checked(x).map_err(|e| e.to_string())?.fixes.len()),
        "problem" => problem(x).into(),
        "tidy" => json!(tidy(&one(x)?)),
        "lasting" => lasting(&one(x)?).into(),
        "same" => same(&one(&x[0])?, &one(&x[1])?).into(),
        "fixedWords" => fixed_words(&word(x)).into(),
        "kindOf" => kind_of(&word(x)).into(),
        "fits" => fits(&word(&x[0]), &word(&x[1])).into(),
        "allow" => allow(&word(&x[0]), &word(&x[1])).into(),
        // Every byte was one sign.
        "place" => place(&word(x).chars().map(|c| c as u8).collect::<Vec<_>>()).map_or(json!(-1), |at| json!(at)),
        "tags" => short(tags_of(&word(x))),
        "put" => short(put_into(&word(&x[0]), &x[1]).into()),
        "complete" => {
            let live = x["live"] == json!(true);
            settings(&complete(&x["c"], Path::new("/work/shop"), live, &word(&x["file"])).map_err(|e| e.to_string())?)
        }
        _ => panic!("nobody knows {name}"),
    })
}

/// The part around the first difference
fn apart(a: &str, b: &str) -> String {
    let at = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let from = (0..=at.saturating_sub(120).min(a.len())).rev().find(|i| a.is_char_boundary(*i)).unwrap_or(0);
    js::cut(&a[from..], 400).to_string()
}

#[test]
#[ignore = "needs the lines of version 1"]
fn same_as_version_1() {
    let folder = std::env::var("UNSNAG_GOLDEN").expect("say in UNSNAG_GOLDEN where the lines are");
    let all = std::fs::read_to_string(PathBuf::from(folder).join("patch-config.jsonl")).expect("the lines");
    let all: Vec<&str> = all.lines().collect();
    let next = AtomicUsize::new(0);
    // What was asked -> how many are equal, and how many there are
    let count: Mutex<BTreeMap<String, (usize, usize)>> = Mutex::default();
    let work = || {
        while let Some(line) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
            let line = parse(line).expect("JSON");
            let name = line["f"].as_str().expect("a name");
            let (new, kind) = match answer(name, &line["in"]) {
                Ok(new) => (text(&new), "out"),
                Err(why) => (text(&why), "error"),
            };
            let was = if line.get("error").is_some() { "error" } else { "out" };
            let old = text(&line[was]);
            let mut count = count.lock().expect("nobody has failed");
            let n = count.entry(format!("{name}{}", if was == "error" { " (refused)" } else { "" })).or_default();
            n.1 += 1;
            if kind == was && new == old {
                n.0 += 1;
            } else if n.1 - n.0 <= 3 {
                let asked = text(&line["in"]);
                println!("--- {name} {}\n  was {was} {}\n  now {kind} {}", js::cut(&asked, 500), apart(&old, &new), apart(&new, &old));
            }
        }
    };
    std::thread::scope(|s| (0..THREADS).for_each(|_| drop(s.spawn(work))));
    let count = count.into_inner().expect("nobody has failed");
    for (name, (same, all)) in &count {
        println!("{name}: {same} of {all} equal");
    }
    let bad: usize = count.values().map(|(same, all)| all - same).sum();
    assert_eq!(bad, 0, "answers are different");
}
