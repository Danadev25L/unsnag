//! JSON as version 1 writes it, letter by letter: `1` and not `1.0`, `0.00001` and not `1e-5`.

use pacenote::{Result, js};
use serde::Serialize;
use serde_json::Value;
use serde_json::ser::{CompactFormatter, Formatter, PrettyFormatter, Serializer};
use std::io;

/// Writes numbers like JavaScript and leaves everything else to the other one.
struct Plain<F>(F);

macro_rules! same {
    ($($name:ident($($arg:ident: $t:ty),*)),* $(,)?) => {
        $(fn $name<W: ?Sized + io::Write>(&mut self, w: &mut W $(, $arg: $t)*) -> io::Result<()> { self.0.$name(w $(, $arg)*) })*
    };
}

impl<F: Formatter> Formatter for Plain<F> {
    fn write_f64<W: ?Sized + io::Write>(&mut self, w: &mut W, value: f64) -> io::Result<()> {
        w.write_all(js::number(value).as_bytes())
    }
    same!(
        begin_array(),
        end_array(),
        begin_array_value(first: bool),
        end_array_value(),
        begin_object(),
        end_object(),
        begin_object_key(first: bool),
        end_object_key(),
        begin_object_value(),
        end_object_value(),
    );
}

fn write<F: Formatter>(x: &impl Serialize, form: F) -> String {
    let mut out = Vec::new();
    // Nothing we write has keys that are no texts, and memory does not fail.
    let _ = x.serialize(&mut Serializer::with_formatter(&mut out, Plain(form)));
    String::from_utf8(out).unwrap_or_default()
}

/// `JSON.parse(text)`
pub fn parse(text: &str) -> Result<Value> {
    Ok(serde_json::from_str(&js::mend(text))?)
}

/// `JSON.stringify(x)`
pub fn text(x: &impl Serialize) -> String {
    write(x, CompactFormatter)
}

/// `JSON.stringify(x, null, spaces)`
pub fn pretty(x: &impl Serialize, spaces: usize) -> String {
    write(x, PrettyFormatter::with_indent(" ".repeat(spaces).as_bytes()))
}

/// `Boolean(x)`: nothing, `false`, `0` and `""` count as not given
pub fn truthy(x: Option<&Value>) -> bool {
    match x {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_none_or(|n| n != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// `Object.entries(x)`: names and values, those that are whole numbers first
pub fn entries(x: &Value) -> Vec<(String, Value)> {
    let listed = |i: usize, x: Value| (i.to_string(), x);
    match x {
        Value::Object(o) => {
            let mut all: Vec<_> = o.iter().map(|(name, x)| (name.clone(), x.clone())).collect();
            all.sort_by_key(|(name, _)| place(name).unwrap_or(u32::MAX));
            all
        }
        Value::Array(l) => l.iter().cloned().enumerate().map(|(i, x)| listed(i, x)).collect(),
        Value::String(s) => s.chars().enumerate().map(|(i, c)| listed(i, c.to_string().into())).collect(),
        _ => Vec::new(),
    }
}

/// The number that a name is, if JavaScript would take it for the place in a list
fn place(name: &str) -> Option<u32> {
    name.parse().ok().filter(|n: &u32| *n < u32::MAX && n.to_string() == name)
}

/// `String(x)`, for what should be a text and is something else. Nothing is an empty text.
pub fn said(x: Option<&Value>) -> String {
    match x {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(l)) => l.iter().map(|x| said(Some(x))).collect::<Vec<_>>().join(","),
        Some(Value::Object(_)) => "[object Object]".into(),
        Some(x) => text(x),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn names_that_are_numbers_come_first() {
        let names = |x: Value| entries(&x).into_iter().map(|(name, _)| name).collect::<Vec<_>>().join(" ");
        assert_eq!(names(json!({"b": 1, "10": 1, "a": 1, "2": 1, "01": 1})), "2 10 b a 01");
        assert_eq!(names(json!(["x", "y"])), "0 1");
        assert_eq!(names(json!(true)), "");
    }

    #[test]
    fn looks_like_javascript() {
        let x = json!({"a": 1.0, "b": 0.00001, "c": [], "d": {}, "e": [1, "ü\n\u{1}"], "f": 1.5, "g": null});
        assert_eq!(text(&x), r#"{"a":1,"b":0.00001,"c":[],"d":{},"e":[1,"ü\n\u0001"],"f":1.5,"g":null}"#);
        assert_eq!(pretty(&json!({"a": [1, {"b": true}], "c": []}), 1), "{\n \"a\": [\n  1,\n  {\n   \"b\": true\n  }\n ],\n \"c\": []\n}");
    }
}
