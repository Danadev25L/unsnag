//! Reads the command line. What is wrong with it is said in the words of version 1, which had them from Node.js.

use indexmap::IndexMap;
use pacenote::js;
use std::collections::VecDeque;

/// Name, letter (or nothing), and whether a value belongs to it
pub type Known = (&'static str, &'static str, bool);

/// What was typed in
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Given {
    values: IndexMap<&'static str, Vec<String>>,
    /// everything that is no option
    pub rest: Vec<String>,
}

impl Given {
    pub fn has(&self, name: &str) -> bool {
        self.values.contains_key(name)
    }

    /// The value of an option. Whoever gives it twice means the last one.
    pub fn text(&self, name: &str) -> Option<&str> {
        self.values.get(name)?.last().map(String::as_str)
    }

    /// All values of an option. Each of them can hold several, with commas between them.
    pub fn words(&self, name: &str) -> Vec<String> {
        let all = self.values.get(name).into_iter().flatten().flat_map(|v| v.split(','));
        all.map(js::trim).filter(|w| !w.is_empty()).map(String::from).collect()
    }

    pub fn set(&mut self, name: &'static str, value: String) {
        self.values.insert(name, vec![value]);
    }
}

/// `-t` or `--task`, as it stands in an error
fn both((name, letter, _): &Known) -> String {
    if letter.is_empty() { format!("--{name}") } else { format!("-{letter}, --{name}") }
}

/// One option as it was typed in, and the value that stands right in it, as in `--port=80` or `-p80`
fn split(arg: &str) -> (String, Option<String>) {
    if !arg.starts_with("--") {
        let end = arg.char_indices().nth(2).map_or(arg.len(), |(i, _)| i);
        return (arg[..end].into(), Some(arg[end..].to_string()).filter(|v| !v.is_empty()));
    }
    let from = arg.char_indices().nth(3).map_or(arg.len(), |(i, _)| i);
    match arg[from..].find('=') {
        Some(k) => (arg[..from + k].into(), Some(arg[from + k + 1..].into())),
        None => (arg.into(), None),
    }
}

/// `-qy` is `-q -y`, and `-qmopus` is `-q -mopus`.
fn apart(arg: &str, known: &[Known]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, c) in arg.char_indices().skip(1) {
        let letter = c.to_string();
        if known.iter().any(|k| k.1 == letter && k.2) {
            out.push(format!("-{}", &arg[i..]));
            break;
        }
        out.push(format!("-{letter}"));
    }
    out
}

/// Puts apart what was typed in. An error is a sentence for the person who did it.
pub fn parse(args: Vec<String>, known: &'static [Known]) -> Result<Given, String> {
    let mut given = Given::default();
    let mut args = VecDeque::from(args);
    while let Some(arg) = args.pop_front() {
        if arg == "--" {
            given.rest.extend(args);
            break;
        }
        if !arg.starts_with('-') || arg == "-" {
            given.rest.push(arg);
            continue;
        }
        let (name, inside) = split(&arg);
        let option = known.iter().find(|k| if name.starts_with("--") { k.0 == &name[2..] } else { k.1 == &name[1..] });
        if !name.starts_with("--") && inside.is_some() && !option.is_some_and(|k| k.2) {
            apart(&arg, known).into_iter().rev().for_each(|a| args.push_front(a));
            continue;
        }
        let Some(option) = option else { return Err(format!("Unknown option '{name}'")) };
        let value = match (option.2, inside) {
            (false, Some(_)) => return Err(format!("Option '{}' does not take an argument", both(option))),
            (false, None) => String::new(),
            (true, Some(value)) => value,
            (true, None) => {
                let Some(next) = args.pop_front() else { return Err(format!("Option '{} <value>' argument missing", both(option))) };
                if next.starts_with('-') && next.len() > 1 {
                    let way =
                        if name.starts_with("--") { format!("'{name}=-XYZ'") } else { format!("'--{}=-XYZ' or '{name}-XYZ'", option.0) };
                    return Err(format!(
                        "Option '{name}' argument is ambiguous.\nDid you forget to specify the option argument for '{name}'?\nTo specify an option argument starting with a dash use {way}."
                    ));
                }
                next
            }
        };
        given.values.entry(option.0).or_default().push(value);
    }
    Ok(given)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KNOWN: &[Known] =
        &[("task", "t", true), ("model", "m", true), ("port", "", true), ("json", "", false), ("quiet", "q", false), ("write", "w", false)];

    fn read(line: &str) -> Result<Given, String> {
        parse(line.split(' ').filter(|w| !w.is_empty()).map(String::from).collect(), KNOWN)
    }

    #[test]
    fn options_stand_anywhere_and_in_every_form() {
        let g = read("check -t a,b --task c -qw --model=x --json -mlast -- --json -").expect("fine");
        assert_eq!(g.words("task"), ["a", "b", "c"]);
        assert_eq!((g.text("model"), g.text("port")), (Some("last"), None));
        assert!(g.has("quiet") && g.has("write") && g.has("json") && !g.has("port"));
        assert_eq!(g.rest, ["check", "--json", "-"]);
        assert_eq!(read("-qmopus --port=").expect("fine").text("model"), Some("opus"));
        assert_eq!(read("--port=-1").expect("fine").text("port"), Some("-1"));
    }

    /// What Node.js says, word for word
    #[test]
    fn what_is_wrong_is_said() {
        let no = |line| read(line).expect_err(line);
        assert_eq!(no("--wrong"), "Unknown option '--wrong'");
        assert_eq!(no("--wrong=1"), "Unknown option '--wrong'");
        assert_eq!(no("-x"), "Unknown option '-x'");
        assert_eq!(no("-qx"), "Unknown option '-x'");
        assert_eq!(no("-xq"), "Unknown option '-x'");
        assert_eq!(no("--task"), "Option '-t, --task <value>' argument missing");
        assert_eq!(no("--port"), "Option '--port <value>' argument missing");
        assert_eq!(no("--json=1"), "Option '--json' does not take an argument");
        assert_eq!(no("--write=1"), "Option '-w, --write' does not take an argument");
        assert_eq!(
            no("--model --json"),
            "Option '--model' argument is ambiguous.\nDid you forget to specify the option argument for '--model'?\nTo specify an option argument starting with a dash use '--model=-XYZ'."
        );
        assert_eq!(
            no("-m -q"),
            "Option '-m' argument is ambiguous.\nDid you forget to specify the option argument for '-m'?\nTo specify an option argument starting with a dash use '--model=-XYZ' or '-m-XYZ'."
        );
    }
}
