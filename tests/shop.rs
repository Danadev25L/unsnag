//! Three tasks in the demo shop, the fixes that make them possible, and a visitor who only goes by names.
#![allow(dead_code)]

use pacenote::js;
use regex::Regex;
use serde_json::{Value, json};

/// Starts a copy of the demo shop
pub const SERVE: &str = concat!("\"", env!("CARGO_BIN_EXE_unsnag"), "\" demo-shop --port {port}");

fn state(js: &str) -> Value {
    json!({ "js": format!("fetch('/state.json').then((r) => r.json()).then((s) => {js})") })
}

// Tasks, as they stand in unsnag.json
pub fn save() -> Value {
    json!({ "name": "save", "goal": "Save the iron-on patch for later.", "done": { "at": "/saved", "text": ["Iron-on patch", "Silk thread"] } })
}
pub fn gift() -> Value {
    json!({ "name": "gift", "start": "/bag", "goal": "Have my things wrapped as a gift.", "done": state("s.gift === true") })
}
pub fn tape() -> Value {
    json!({ "name": "tape", "start": "/bag", "hold": true, "goal": "I need four rolls of hem tape instead of two.", "done": state("s.bag.some((l) => l.id === 9 && l.n === 4)") })
}

// Fixes, as they stand in unsnag.patch.json
pub fn heart() -> Value {
    json!({ "page": "/", "find": ".card .ib[data-do=\"save\"]", "set": { "role": "button", "aria-label": "Save {text:h3} for later", "aria-pressed": "{is:.on}" }, "why": "A heart without a name" })
}
pub fn wrap() -> Value {
    json!({ "page": "/bag", "find": ".sw[data-do=\"gift\"]", "set": { "role": "switch", "aria-label": "Wrap it as a gift", "aria-checked": "{is:.on}" }, "why": "A switch without a name" })
}
pub fn more() -> Value {
    json!({ "page": "/bag", "find": ".ib[data-do=\"count\"][data-by=\"1\"]", "set": { "role": "button", "aria-label": "One more {text:.grow b}" }, "why": "A plus without a name" })
}
/// Nobody needs this one for a task, but it is a real button, so axe counts it. A clickable `<div>` without a name is no mistake for axe.
pub fn add() -> Value {
    json!({ "page": "*", "find": "button[data-do=\"add\"]", "set": { "aria-label": "Put {text:h3} in the bag" }, "why": "A button without a name" })
}

/// A fix the way the AI has to write it.
pub fn wrote(fix: &Value) -> Value {
    let set: Vec<Value> = fix["set"].as_object().into_iter().flatten().map(|(a, v)| json!({ "attribute": a, "value": v })).collect();
    json!({ "page": fix["page"].as_str().unwrap_or("*"), "find": fix["find"], "set": set, "why": fix["why"].as_str().unwrap_or_default() })
}

/// Knows what to press by its name. If nothing has this name, it tries something without one, and gives up.
/// Reads the pages of Unsnag's visitors, and the notes of Pacenote that `init` uses.
pub fn goes(text: &str) -> String {
    let find = |pattern: &str| js::re(pattern, "").captures(text).map(|c| c[1].to_string());
    let task = text.lines().next().unwrap_or_default();
    let (name, times) = match () {
        () if task.contains("iron-on") => ("Save Iron-on patch for later", 1),
        () if task.contains("gift") => ("Wrap it as a gift", 1),
        () => ("One more Hem tape", 2),
    };
    let did = Regex::new(r"(?m)^[0-9]+\. clicked").expect("a fixed pattern").find_iter(text).count();
    if let Some(it) = find(&format!(r#""{name}"[^\n]*\[ref=(\d+)\]"#)).or_else(|| find(&format!(r"\[(\d+)\] switch {name}"))) {
        return if did < times { format!("click {it}") } else { "done it is done".into() };
    }
    match find(r"- generic \[ref=(\d+)\] \[cursor=pointer\]") {
        Some(blank) if did == 0 => format!("click {blank}"),
        _ => "fail nothing here says what it does".into(),
    }
}
