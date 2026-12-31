//! What came out, for people and for coding agents: a page to read, replays, a list of fixes
//! to build into the source, and the files for the website.
//!
//! On the page every try is a thread. Its length is the number of steps, a loop is a place
//! where the visitor got stuck, a knot at the end means that the task was done.
//!
//! Names and texts come from the website, so they are never put into the page as HTML.

use crate::config::{Config, Task};
use crate::improve::{Check, Named, Outcome};
use crate::json;
use crate::patch::{Fix, Patch, Proven, build, tidy};
use crate::snags::{Place, SNAGS, snags_of};
use crate::stats::{Compared, Numbers};
use crate::visit::Visit;
use indexmap::{IndexMap, IndexSet};
use pacenote::trace::{self, Trace};
use pacenote::{Error, Result, js};
use serde::Serialize;
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::fmt::Write;
use std::path::{Component, Path, PathBuf};

// --------------------------------------------------------------- numbers and words

/// Text that stays text in HTML
pub fn safe(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + s.len() / 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Shortens a text to `n` signs, with a sign that something is missing. A space before it stays.
pub(crate) fn cut(s: &str, n: usize) -> String {
    if js::len(s) > n { format!("{}…", js::slice(s, 0, n - 1)) } else { s.to_string() }
}

/// 1234567 is 1,234,567
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "1 fix", "2 fixes". With an empty `many` an s is put behind it.
pub(crate) fn few(n: usize, one: &str, many: &str) -> String {
    let word = match (n, many) {
        (1, _) => one.to_string(),
        (_, "") => format!("{one}s"),
        _ => many.to_string(),
    };
    format!("{} {word}", grouped(n as u64))
}

pub(crate) fn money(c: f64) -> String {
    format!("${}", js::fixed(c, if c < 0.1 { 3 } else { 2 }))
}

pub(crate) fn time(ms: u64) -> String {
    let of = |n: f64| js::number(js::round(ms as f64 / n));
    if ms < 90000 { format!("{} seconds", of(1000.0)) } else { format!("{} minutes", of(60000.0)) }
}

/// How much less it is, in percent
pub(crate) fn percent(from: usize, to: usize) -> String {
    let less = if from > 0 { (1.0 - to as f64 / from as f64) * 100.0 } else { 0.0 };
    js::number(js::round(less))
}

/// How likely it is that luck did it, said the way people say it.
pub fn odds(p: f64) -> String {
    if p >= 0.05 {
        let often = if p > 0.95 { "almost always".into() } else { format!("{} times in 100", js::number(js::round(p * 100.0))) };
        return format!("This can still be luck: without any effect, a result this good comes up {often}. More tries would tell.");
    }
    let n = 1.0 / p;
    if n > 1e9 {
        return "It is practically impossible that this is luck.".into();
    }
    let round = 10f64.powi((n.log10().floor() as i32 - 1).max(0));
    format!("Luck alone gives a result this good about once in {} times.", grouped((js::round(n / round) * round) as u64))
}

type Set = IndexMap<String, String>;

/// The names a fix gives, as people would say them.
fn called(set: &Set) -> &str {
    ["aria-label", "alt", "aria-valuetext"].iter().filter_map(|a| set.get(*a)).find(|v| !v.is_empty()).map_or("", |v| v)
}

fn pair(attribute: &str, value: &str) -> String {
    format!("{attribute}=\"{value}\"")
}

/// The role and the states a fix gives
fn states(set: &Set) -> String {
    let role = set.get("role").filter(|r| !r.is_empty()).cloned();
    let rest = set.iter().filter(|(a, _)| !matches!(a.as_str(), "role" | "aria-label" | "alt")).map(|(a, v)| pair(a, v));
    role.into_iter().chain(rest).collect::<Vec<_>>().join(", ")
}

/// Fixes with their number, by the page they are for
fn by_page(fixes: &[Fix]) -> IndexMap<&str, Vec<(usize, &Fix)>> {
    let mut all: IndexMap<&str, Vec<_>> = IndexMap::new();
    for (i, f) in fixes.iter().enumerate() {
        all.entry(f.page.as_deref().unwrap_or_default()).or_default().push((i, f));
    }
    all
}

/// The order of a dictionary, `a.localeCompare(b)`: signs, digits, letters. Only for equal letters do accents count, and then capitals.
fn by_word(a: &str, b: &str) -> Ordering {
    const SIGNS: &str = " _-,;:!?.'\"()[]{}@*/\\&#%`^+<=>|~$";
    const ACCENTS: [(&str, char); 8] =
        [("àáâãäå", 'a'), ("ç", 'c'), ("èéêë", 'e'), ("ìíîï", 'i'), ("ñ", 'n'), ("òóôõö", 'o'), ("ùúûü", 'u'), ("ýÿ", 'y')];
    let low = |c: char| c.to_lowercase().next().unwrap_or(c);
    let plain = |c: char| ACCENTS.iter().find(|(all, _)| all.contains(c)).map_or(c, |(_, to)| *to);
    let place = |c: char| match SIGNS.chars().position(|s| s == c) {
        Some(k) => (0, k as u32),
        None => (1, plain(low(c)) as u32),
    };
    let first = a.chars().map(place).cmp(b.chars().map(place));
    first.then_with(|| a.chars().map(low).cmp(b.chars().map(low))).then_with(|| b.cmp(a))
}

// ------------------------------------------------------------------ the page

const STYLE: &str = include_str!("report.css");
const KEY: &str = include_str!("report.key.html");

/// Names of the other files, for the links on the page. An empty text means that there is none.
#[derive(Clone, Debug, Default)]
pub struct Links {
    pub replays: String,
    pub list: String,
    pub script: String,
}

/// One try as a thread, drawn into a strip that is `wide` for `most` steps. Returns what it says, and the drawing.
fn thread(v: &Visit, y: usize, wide: usize, most: usize) -> (String, String) {
    let unit = (wide - 24) as f64 / most as f64;
    let stuck: IndexSet<usize> = snags_of(v).iter().map(|s| s.turn).filter(|t| t + 1 < v.turns.len() || v.ok).collect();
    let n = |x: f64| js::number(js::fixed(x, 1).parse().unwrap_or_default());
    let mut x = 6.0;
    let mut d = format!("M{} {y}", n(x));
    for i in 0..v.steps.max(1) {
        let to = x + unit;
        let half = n(x + unit / 2.0);
        _ = if stuck.contains(&i) {
            let r = f64::min(8.0, unit * 0.62);
            let up = y - 15;
            write!(d, "C{} {y},{} {up},{half} {up}S{} {y},{} {y}", n(to + r), n(to + r * 0.6), n(x - r), n(to))
        } else {
            write!(d, "Q{half} {},{} {y}", n(y as f64 + if i % 2 == 1 { 1.6 } else { -1.6 }), n(to))
        };
        x = to;
    }
    let mut say = format!(
        "{}, {}",
        if v.ok {
            "done"
        } else if v.done {
            "it had worked, but the visitor could not tell"
        } else {
            "not done"
        },
        few(v.steps, "step", "")
    );
    if !stuck.is_empty() {
        say += &format!(", stuck {}", few(stuck.len(), "time", ""));
    }
    if !v.ok {
        say += &format!(". {}", cut(&v.why, 160));
    }
    let at = n(x);
    let end = if v.ok || v.done {
        format!(r#"<circle class="knot{}" cx="{}" cy="{y}" r="4.4"/>"#, if v.ok { "" } else { " hollow" }, n(x + 4.0))
    } else {
        format!(r#"<path class="frayed" d="M{at} {y}l9 -6M{at} {y}l11 .5M{at} {y}l8 6.5"/>"#)
    };
    let svg = format!(
        r#"<g><title>{}</title><path class="thread" d="{d}"/>{end}<rect x="0" y="{}" width="{wide}" height="24" fill="none" pointer-events="all"/></g>"#,
        safe(&say),
        y - 17
    );
    (say, svg)
}

/// All tries of one task, one below the other.
fn strip(list: &[&Visit], most: usize, name: &str) -> String {
    if list.is_empty() {
        return String::new();
    }
    let wide = 430;
    let all: Vec<_> = list.iter().enumerate().map(|(i, v)| thread(v, 20 + i * 24, wide, most)).collect();
    let label: Vec<_> = all.iter().enumerate().map(|(i, (say, _))| format!("Try {}: {say}", i + 1)).collect();
    let svg: String = all.iter().map(|(_, svg)| svg.as_str()).collect();
    format!(
        r#"<svg class="{name}" viewBox="0 0 {wide} {}" role="img" aria-label="{}">{svg}</svg>"#,
        list.len() * 24 + 6,
        safe(&label.join(". "))
    )
}

fn score(list: &[&Visit], when: &str) -> String {
    let steps: usize = list.iter().map(|v| v.steps).sum();
    let average = js::fixed(steps as f64 / list.len().max(1) as f64, 1).replacen(".0", "", 1);
    let ok = list.iter().filter(|v| v.ok).count();
    format!(r#"<span class="score" data-when="{when}">{ok} of {} done, {average} steps on average</span>"#, list.len())
}

/// The threads of some tasks, before and with the fixes.
fn threads(tasks: &[&Task], r: &Outcome, most: usize) -> String {
    let mut out = String::from(
        r#"<table class="tries"><thead><tr><th scope="col">Task</th><th scope="col">Before</th><th scope="col">With the fixes</th></tr></thead><tbody>"#,
    );
    for t in tasks {
        let of = |l: &'static str, visits: &[Visit], name: &str| {
            let mine: Vec<&Visit> = visits.iter().filter(|v| v.task == t.name).collect();
            format!("<td>{}{}</td>", strip(&mine, most, name), score(&mine, l))
        };
        let goal = if t.goal == t.name { String::new() } else { format!(r#"<span class="goal">{}</span>"#, safe(&t.goal)) };
        let (before, after) = (of("Before", &r.before, "b"), of("With the fixes", &r.after, "a"));
        out += &format!(r#"<tr><th scope="row">{}{goal}</th>{before}{after}</tr>"#, safe(&t.name));
    }
    out + "</tbody></table>"
}

/// Where visitors got stuck before, in one line each.
fn trouble(p: &Place) -> String {
    let mut what: Vec<_> = p.what.iter().collect();
    what.sort_by(|a, b| b.1.cmp(a.1));
    let say = |w: &str| SNAGS.iter().find(|(name, _)| *name == w).map_or("", |(_, say)| say);
    what.iter().map(|(w, n)| if **n > 1 { format!("{} ({n} times)", say(w)) } else { say(w).into() }).collect::<Vec<_>>().join(", ")
}

/// The table of the places where most visitors got stuck
fn stuck(places: &[Place]) -> String {
    let rows: String = places
        .iter()
        .filter(|p| !p.css.is_empty() && p.visits > 0)
        .take(12)
        .map(|p| {
            let hint = if p.hint.is_empty() { String::new() } else { format!(" ({})", safe(&cut(&p.hint, 40))) };
            let name =
                if p.name.is_empty() { format!("something without a name{hint}") } else { format!("“{}”", safe(&cut(&p.name, 60))) };
            let (page, css) = (safe(&p.page), safe(&cut(&p.css, 90)));
            format!(
                "<tr><td><code>{page}</code></td><td>{name}<br><code>{css}</code></td><td>{}</td><td>{}</td></tr>",
                safe(&trouble(p)),
                p.visits
            )
        })
        .collect();
    if rows.is_empty() {
        return rows;
    }
    format!(
        r#"<section><h2>Where visitors got stuck before</h2><div class="scroll"><table class="stuck"><thead><tr><th scope="col">Page</th><th scope="col">What they used</th><th scope="col">What happened</th><th scope="col">Tries</th></tr></thead><tbody>{rows}</tbody></table></div></section>"#
    )
}

/// One fix as a row: what it gives, what it is for, and how many tries used it
fn fix(f: &Fix, n: Option<&Named>) -> String {
    let examples = n.map(|n| n.examples.as_slice()).unwrap_or_default();
    let mut names: IndexSet<&str> = examples.iter().map(|e| called(&e.set)).filter(|x| !x.is_empty()).collect();
    names.truncate(3);
    if names.is_empty() && !called(&f.set).is_empty() {
        names.insert(called(&f.set));
    }
    let rest = safe(&states(&f.set));
    let gives = if names.is_empty() {
        rest
    } else {
        let said: Vec<_> = names.iter().map(|x| format!("“{}”", safe(&cut(x, 90)))).collect();
        let rest = if rest.is_empty() { rest } else { format!(r#"<span class="goal">{rest}</span>"#) };
        format!("{}{rest}", said.join(", "))
    };
    let used = n.and_then(|n| n.used).map(|n| few(n, "try", "tries")).unwrap_or_default();
    format!("<tr><td>{gives}</td><td>{}<br><code>{}</code></td><td>{used}</td></tr>", safe(&f.why), safe(&f.find))
}

/// All fixes, page by page, those for every page first
fn fixes(r: &Outcome) -> String {
    let mut pages: Vec<_> = by_page(&r.fixes).into_iter().collect();
    pages.sort_by(|(a, _), (b, _)| b.is_empty().cmp(&a.is_empty()).then_with(|| by_word(a, b)));
    let tables: String = pages
        .iter()
        .map(|(page, list)| {
            let head = if page.is_empty() { "On every page".to_string() } else { format!("On <code>{}</code>", safe(page)) };
            let rows: String = list.iter().map(|(i, f)| fix(f, r.named.get(*i))).collect();
            format!(r#"<h3>{head}</h3><table class="fixes"><tbody>{rows}</tbody></table>"#)
        })
        .collect();
    format!(
        "<section><h2>{}</h2><p>Each one adds a hidden name, a role or a state. On the right is how many of the {} last tries used it.</p>\n{tables}\n</section>",
        few(r.fixes.len(), "fix", "fixes"),
        r.all.after.tries
    )
}

/// The first lines: is it better, and could that be luck?
fn lead(r: &Outcome, held: usize) -> String {
    let (before, after) = (&r.all.before, &r.all.after);
    let fewer = if after.steps < before.steps {
        format!("They also need {} % fewer steps ({} before, {} now). ", percent(before.steps, after.steps), before.steps, after.steps)
    } else {
        String::new()
    };
    let mut out = format!("<p class=\"lead\">{fewer}{}</p>\n", safe(&odds(r.all.chance)));
    if let Some(hold) = &r.hold {
        out += &format!(
            r#"<p class="lead">On the {} that the AI writing the fixes never heard of, it went from {} to {} of {}.</p>"#,
            few(held, "task", ""),
            hold.before.ok,
            hold.after.ok,
            hold.after.tries
        );
    }
    out
}

/// What the fixes have not changed, and how other AIs did
fn rest(r: &Outcome) -> String {
    let (pages, axe) = (r.safe.pages, &r.safe.axe);
    let same = if r.fixes.is_empty() {
        "Nothing was changed.".to_string()
    } else {
        let were = if pages == 1 { "was" } else { "were" };
        let pictures = if r.safe.pictures { ", and the same picture in Chrome, dot by dot" } else { "" };
        format!(
            "People see no difference. {} {were} compared with and without the fixes: the same styles and boxes{pictures}.",
            few(pages, "page", "")
        )
    };
    let dropped = match r.dropped.len() {
        0 => String::new(),
        n => format!(
            "<li>{} thrown away, because they were not true, did nothing or could be noticed.</li>",
            few(n, "idea was", "ideas were")
        ),
    };
    let rows: String = r
        .also
        .iter()
        .map(|m| {
            let (b, a) = (&m.all.before, &m.all.after);
            format!(
                r#"<tr><th scope="row">{}</th><td>{} of {}</td><td>{} of {}</td><td>{} → {}</td></tr>"#,
                safe(&m.model),
                b.ok,
                b.tries,
                a.ok,
                a.tries,
                b.steps,
                a.steps
            )
        })
        .collect();
    let also = if rows.is_empty() {
        rows
    } else {
        format!(
            r#"<h3>Other AIs</h3><table><thead><tr><th scope="col">Visitor</th><th scope="col">Before</th><th scope="col">With the fixes</th><th scope="col">Steps</th></tr></thead><tbody>{rows}</tbody></table>"#
        )
    };
    format!(
        "<section><h2>Did anything else change?</h2>\n<ul>\n<li>{same}</li>\n<li>Accessibility errors on these pages (axe-core): {} before, <span class=\"now\">{} with the fixes</span>.</li>\n{dropped}\n</ul>\n{also}\n</section>",
        axe.before, axe.after
    )
}

/// How the fixes get into the website
fn next(files: &Links) -> String {
    let script = if files.script.is_empty() { "unsnag.js" } else { &files.script };
    let list = if files.list.is_empty() {
        String::new()
    } else {
        format!(r#" <a href="{0}">{0}</a> lists them for you or your coding agent."#, safe(&files.list))
    };
    format!(
        r#"<section><h2>What to do now</h2>
<p>Put this line first into the head of every page. It is one small file, and <code>unsnag.off()</code> in the browser console takes everything away again.</p>
<pre><code>&lt;script src="/{}"&gt;&lt;/script&gt;</code></pre>
<p>Or build the fixes into your source, which is even better.{list} After that the file is not needed any more.</p>
<p>To find out when something breaks again, run <code>unsnag check</code> with your tests.</p></section>"#,
        safe(script)
    )
}

/// The page to read. `files`: names of the other files, for the links.
pub fn html(r: &Outcome, files: &Links) -> String {
    let good = !r.fixes.is_empty();
    let (before, after) = (&r.all.before, &r.all.after);
    let title = safe(&if good {
        format!("AI agents now finish {} of {} tries. Before the fixes it was {}.", after.ok, after.tries, before.ok)
    } else {
        format!("AI agents finished {} of {} tries. There was nothing to fix.", before.ok, before.tries)
    });
    let (held, open): (Vec<&Task>, Vec<&Task>) = r.tasks.iter().partition(|t| t.hold);
    let most = r.before.iter().chain(&r.after).map(|v| v.steps).max().unwrap_or(0).max(4);
    let lead = if good { lead(r, held.len()) } else { "\n".into() };
    let watch = if files.replays.is_empty() {
        String::new()
    } else {
        format!(r#" <a href="{}">Watch the tries step by step</a>"#, safe(&files.replays))
    };
    let kept = if held.is_empty() {
        String::new()
    } else {
        format!(
            "<h2>Tasks the fixer never heard of</h2><p>These were kept back. They show whether the website has really become clearer, or whether the fixes only fit the tasks above.</p>{}",
            threads(&held, r, most)
        )
    };
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<title>{title}</title>
<style>
{STYLE}</style>
</head>
<body>
<header>
<h1>{title}</h1>
{lead}
<p class="soft">{date}. Visitors: {visitor}. Fixes by {fixer}. {calls}, {cost}, {took}.{watch}</p>
{KEY}
</header>
<section aria-label="All tries">
{all}
{kept}
</section>
{stuck}
{fixes}
{rest}
{next}
<footer></footer>
</body>
</html>
"#,
        date = safe(js::slice(&r.date, 0, 10)),
        visitor = safe(&r.models.visitor),
        fixer = safe(&r.models.fixer),
        calls = few(r.spent.calls as usize, "AI call", ""),
        cost = money(r.spent.cost),
        took = time(r.ms),
        all = threads(&open, r, most),
        stuck = stuck(&r.places),
        fixes = if good { fixes(r) } else { String::new() },
        rest = rest(r),
        next = if good { next(files) } else { String::new() },
    )
}

// ------------------------------------------------------------- for coding agents

/// Text as code in Markdown. Text with ` in it needs more of them around it.
fn tick(s: &str) -> String {
    let most = s.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let (around, gap) = ("`".repeat(most + 1), if most > 0 { " " } else { "" });
    format!("{around}{gap}{s}{gap}{around}")
}

/// One fix as a point on the list
fn point(f: &Fix, n: Option<&Named>) -> String {
    let examples = n.map(|n| n.examples.as_slice()).unwrap_or_default();
    let mut out = format!("- [ ] {}\n  - Element: {}", if f.why.is_empty() { "This says too little." } else { &f.why }, tick(&f.find));
    if let Some(e) = examples.first() {
        out += &format!("\n  - Now: {}", tick(&e.html));
    }
    let gives: Vec<_> = tidy(f).set.iter().map(|(a, v)| tick(&pair(a, v))).collect();
    out += &format!("\n  - Give it: {}", gives.join(" "));
    if f.set.values().any(|v| v.contains('{')) {
        let set = |s: &Set| tick(&s.iter().map(|(a, v)| pair(a, v)).collect::<Vec<_>>().join(" "));
        let all: Vec<_> = examples.iter().map(|x| set(&x.set)).collect();
        out += &format!("\n  - For example: {}", if all.is_empty() { "depends on the page".into() } else { all.join(" or ") });
    }
    out
}

/// The fixes as a to-do list for the source code.
pub fn markdown(r: &Outcome) -> String {
    let pages: Vec<_> = by_page(&r.fixes)
        .iter()
        .map(|(page, list)| {
            let head = if page.is_empty() { "On every page".into() } else { format!("On {}", tick(page)) };
            let points: Vec<_> = list.iter().map(|(i, f)| point(f, r.named.get(*i))).collect();
            format!("## {head}\n\n{}", points.join("\n"))
        })
        .collect();
    format!(
        r#"# Build these fixes into the source

AI agents and screen readers cannot tell what some parts of this website are. Unsnag found them by watching {tries} of {visitor}, {before} of which worked. With the fixes below {after} of {all} worked.

For each point, find the element in the source and add what is missing there. Prefer real HTML over ARIA: a `<button>` instead of a `<div role="button">`, a `<label>` instead of an `aria-label`, an `alt` for a picture. Do not change what people see.

Parts in braces have to be filled in by your code: `{{text:h3}}` is the text of the `h3` inside the closest box that has one, `{{is:.on}}` is `true` if the element matches `.on` and `false` if not, `{{value:input}}` is what is in that field, `{{attr:data-id}}` is an attribute. States must change together with the page.

When all of them are done, remove `unsnag.js` from the website and run `unsnag check --bare`. It has to do as well as before.

{pages}
"#,
        tries = few(r.all.before.tries, "try", "tries"),
        visitor = r.models.visitor,
        before = r.all.before.ok,
        after = r.all.after.ok,
        all = r.all.after.tries,
        pages = pages.join("\n\n"),
    )
}

// ---------------------------------------------------------- for the page of a run

/// Only the numbers, for scripts.
pub fn briefly(r: &Outcome) -> Value {
    let side = |n: &Numbers| json!({ "ok": n.ok, "tries": n.tries, "steps": n.steps });
    let sides = |c: &Compared| json!({ "before": side(&c.before), "after": side(&c.after), "chance": c.chance });
    let with = |mut start: Value, more: Value| {
        if let (Value::Object(all), Value::Object(more)) = (&mut start, more) {
            all.extend(more);
        }
        start
    };
    let also: Vec<_> = r.also.iter().map(|m| with(json!({ "model": m.model }), sides(&m.all))).collect();
    let rest =
        json!({ "hold": r.hold.as_ref().map(sides), "also": also, "models": r.models, "axe": r.safe.axe, "spent": r.spent, "ms": r.ms });
    with(with(json!({ "fixes": r.fixes.len() }), sides(&r.all)), rest)
}

/// Text that stays as it is, in Markdown.
pub fn block(text: &str) -> String {
    format!("<pre>{}</pre>", safe(text))
}

/// Everything in one line, with single spaces
pub(crate) fn flat(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut gap = false;
    for c in s.chars() {
        let space = js::is_space(c);
        match space {
            true if gap => {}
            true => out.push(' '),
            false => out.push(c),
        }
        gap = space;
    }
    out
}

/// What a website writes must not become part of the page.
fn plain(s: &str) -> String {
    let mut out = String::new();
    for c in safe(&cut(&flat(s), 160)).chars() {
        if "|\\`*_[]~".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The result as Markdown, short enough for the summary of a run on GitHub.
pub fn state(r: &Outcome) -> String {
    let (before, after) = (&r.all.before, &r.all.after);
    if r.fixes.is_empty() {
        return format!("### Unsnag: {} of {} worked, no fixes", before.ok, few(before.tries, "try", "tries"));
    }
    let row = |name: &str, c: &Compared| {
        let (b, a) = (&c.before, &c.after);
        format!("| {name} | {} of {} | {} of {} | {} → {} |", b.ok, b.tries, a.ok, a.tries, b.steps, a.steps)
    };
    let mut rows = vec![row("All tasks", &r.all)];
    rows.extend(r.hold.iter().map(|c| row("Tasks the fixer never saw", c)));
    rows.extend(r.also.iter().map(|m| row(&format!("All tasks, {}", plain(&m.model)), &m.all)));
    let luck = if after.ok > before.ok { format!("{} ", odds(r.all.chance)) } else { String::new() };
    format!(
        "### Unsnag: {} → {} of {} work\n\n| | Before | With the fixes | Steps |\n|---|---|---|---|\n{}\n\n{}. {luck}Accessibility errors: {} → {}. {}, {}.",
        before.ok,
        after.ok,
        few(after.tries, "try", "tries"),
        rows.join("\n"),
        few(r.fixes.len(), "fix", "fixes"),
        r.safe.axe.before,
        r.safe.axe.after,
        money(r.spent.cost),
        time(r.ms)
    )
}

/// The same for `check`.
pub fn state_of_check(r: &Check) -> String {
    let good = r.tasks.iter().filter(|t| t.ok).count();
    let rows: Vec<_> = r
        .tasks
        .iter()
        .map(|t| {
            let mark = if t.ok {
                "✅"
            } else if t.lost {
                "❌"
            } else {
                "➖"
            };
            let steps = if t.ok { t.steps.to_string() } else { String::new() };
            let was = if t.was.is_empty() { String::new() } else { format!(" ({} when the fixes were made)", t.was) };
            let more = match t.ok {
                true if t.tries.len() > 1 => format!("at try {}", t.tries.len()),
                true => String::new(),
                false => format!("{}{was}", plain(&t.why)),
            };
            format!("| {mark} | {} | {steps} | {more} |", plain(&t.task))
        })
        .collect();
    let stale: Vec<_> = r.stale.iter().map(|s| format!("{} on {}", plain(&s.fix.find), plain(&s.page))).collect();
    let stale = match stale.len() {
        0 => String::new(),
        n => {
            format!("\n{} nothing any more, and something new has no name there: {}\n", few(n, "fix finds", "fixes find"), stale.join(", "))
        }
    };
    format!(
        "### Unsnag: {good} of {}\n\n| | Task | Steps | |\n|---|---|---|---|\n{}\n{stale}\nVisitor: {}",
        few(r.tasks.len(), "task works", "tasks work"),
        rows.join("\n"),
        plain(&r.model)
    )
}

// ------------------------------------------------------------------------ files

/// All replays together may not be larger than this, in signs.
pub const MOST: usize = 12_000_000;

/// Of every task one try before, a failed one if there is one, and one with the fixes.
pub fn replays(r: &Outcome, max: usize) -> Vec<Trace> {
    let mut picked = Vec::new();
    let mut size = 0;
    for t in &r.tasks {
        let before: Vec<_> = r.before.iter().filter(|v| v.task == t.name).collect();
        let after: Vec<_> = if r.fixes.is_empty() { vec![] } else { r.after.iter().filter(|v| v.task == t.name).collect() };
        // The first of those with the most steps
        let longest = || before.iter().rev().max_by_key(|v| v.steps);
        let hard = before.iter().find(|v| !v.ok).or_else(longest);
        let good = after.iter().find(|v| v.ok).or(after.first());
        for (when, v) in [("before", hard), ("with the fixes", good)] {
            // A result that was read from a file has no traces.
            let Some(v) = v.filter(|v| !v.trace.goal.is_empty()) else { continue };
            let trace = Trace { label: format!("{}, {when}", t.name), ..v.trace.clone() };
            let more = js::len(&json::text(&trace));
            if size + more < max {
                picked.push(trace);
                size += more;
            }
        }
    }
    picked
}

/// `Number(x.toPrecision(2))`
fn two_digits(x: f64) -> f64 {
    let power: i32 = format!("{x:e}").split('e').next_back().and_then(|e| e.parse().ok()).unwrap_or(0);
    js::fixed(x, (1 - power).max(0) as usize).parse().unwrap_or(x)
}

/// The patch file, with the proof that it works.
pub fn patch_of(r: &Outcome) -> Patch {
    let share = |l: &[bool]| format!("{}/{}", l.iter().filter(|ok| **ok).count(), l.len());
    let (before, after) = (&r.all.before, &r.all.after);
    let proof = Proven {
        model: r.models.visitor.clone(),
        tries: after.tries,
        before: before.ok,
        after: after.ok,
        steps_before: before.steps,
        steps_after: after.steps,
        chance: two_digits(r.all.chance),
        tasks: r.all.tasks.iter().map(|t| (t.task.clone(), [share(&t.before), share(&t.after)])).collect(),
        lost: r.lost.clone(),
        left: r.left.clone(),
    };
    Patch { unsnag: 1, made: r.date.clone(), site: r.site.clone(), proof: Some(proof), fixes: r.fixes.iter().map(tidy).collect() }
}

/// Where everything was written to
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Files {
    pub patch: PathBuf,
    pub script: PathBuf,
    pub report: PathBuf,
    pub replays: PathBuf,
    pub list: PathBuf,
    pub result: PathBuf,
}

/// A visit without the long story of every step, which is in the replays
fn slim(v: &Visit) -> Value {
    let mut out = json!(v);
    if let Value::Object(all) = &mut out {
        for heavy in ["trace", "acts", "turns", "broken"] {
            all.shift_remove(heavy);
        }
        let stuck = snags_of(v).into_iter().map(|s| json!({ "what": s.what, "page": s.page, "css": s.css, "name": s.name, "say": s.say }));
        all.insert("stuck".into(), stuck.collect());
    }
    out
}

/// The result as it is kept: everything but the long stories
fn kept(r: &Outcome) -> Value {
    let mut out = json!(r);
    let all = |visits: &[Visit]| visits.iter().map(slim).collect::<Value>();
    out["before"] = all(&r.before);
    out["after"] = all(&r.after);
    out["also"] =
        r.also.iter().map(|m| json!({ "model": m.model, "before": all(&m.before), "after": all(&m.after), "all": m.all })).collect();
    out["lost"] = json!(r.lost);
    out
}

fn name(file: &Path) -> String {
    file.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Writes everything: the patch and unsnag.js next to unsnag.json, the rest into the folder for results.
pub async fn save(r: &Outcome, config: &Config) -> Result<Files> {
    let out = |name: &str| config.out.join(name);
    let files = Files {
        patch: config.patch.clone(),
        script: config.patch.with_file_name("unsnag.js"),
        report: out("report.html"),
        replays: out("replays.html"),
        list: out("FIXES.md"),
        result: out("result.json"),
    };
    let write = async |file: &Path, text: String| {
        tokio::fs::write(file, text).await.map_err(|e| Error::new(format!("{} cannot be written: {e}", near(file))))
    };
    tokio::fs::create_dir_all(&config.out).await.map_err(|e| Error::new(format!("{} cannot be made: {e}", near(&config.out))))?;
    let runs = replays(r, MOST);
    let links = Links {
        replays: if runs.is_empty() { String::new() } else { name(&files.replays) },
        list: name(&files.list),
        script: name(&files.script),
    };
    write(&files.report, html(r, &links)).await?;
    if !runs.is_empty() {
        write(&files.replays, trace::report(&runs, "All tries")).await?;
    }
    write(&files.list, markdown(r)).await?;
    // Results are for looking at and do not belong into the repository.
    if !out(".gitignore").exists() {
        write(&out(".gitignore"), "*\n".into()).await.ok();
    }
    write(&files.result, json::pretty(&kept(r), 1) + "\n").await?;
    if !r.fixes.is_empty() {
        let patch = patch_of(r);
        write(&files.patch, json::pretty(&patch, 2) + "\n").await?;
        write(&files.script, build(&patch.fixes, &patch.made)).await?;
    }
    Ok(files)
}

/// The whole path of a file, without `.` and `..`, seen from this folder
pub(crate) fn resolve(file: impl AsRef<Path>) -> PathBuf {
    let mut out = std::env::current_dir().unwrap_or_default();
    for part in file.as_ref().components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => _ = out.pop(),
            _ => out.push(part),
        }
    }
    out
}

/// The way from one folder to a file. Both are whole paths.
pub(crate) fn relative(from: &Path, to: &Path) -> PathBuf {
    let same = from.components().zip(to.components()).take_while(|(a, b)| a == b).count();
    let up = from.components().skip(same).map(|_| Component::ParentDir);
    up.chain(to.components().skip(same)).collect()
}

/// A path as one would type it.
pub fn near(file: impl AsRef<Path>) -> String {
    let file = file.as_ref();
    let way = relative(&resolve("."), &resolve(file));
    let shown = if way.to_string_lossy().starts_with("..") { file } else { &way };
    shown.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::fs;

    /// Everything version 1 has made of the same results: `GOLDEN=<folder> cargo test --lib report -- --ignored`
    #[test]
    #[ignore = "needs the files of version 1"]
    fn same_as_version_1() {
        let folder = std::env::var("GOLDEN").expect("GOLDEN is the folder with report.jsonl");
        let lines = fs::read_to_string(Path::new(&folder).join("report.jsonl")).expect("report.jsonl");
        let (mut all, mut wrong) = (0, IndexMap::<String, Vec<String>>::new());
        let sum = |text: &str| Sha256::digest(text).iter().map(|b| format!("{b:02x}")).collect::<String>();
        let wait = tokio::runtime::Runtime::new().expect("a runtime");
        let out = std::env::temp_dir().join(format!("unsnag-report-{}", std::process::id()));
        for line in lines.lines() {
            let l: Value = serde_json::from_str(line).expect("a line of JSON");
            let text = |k: &str| l[k].as_str().unwrap_or_default().to_string();
            let mut same = |what: &str, mine: String, theirs: String| {
                all += 1;
                if mine != theirs {
                    let at = mine.bytes().zip(theirs.bytes()).take_while(|(a, b)| a == b).count();
                    let near = |s: &str| {
                        String::from_utf8_lossy(&s.as_bytes()[at.saturating_sub(60).min(s.len())..(at + 60).min(s.len())]).into_owned()
                    };
                    let name = if l["name"].is_string() { text("name") } else { line.chars().take(80).collect() };
                    wrong.entry(what.into()).or_default().push(format!("{name}\n  mine   {}\n  theirs {}", near(&mine), near(&theirs)));
                }
            };
            if l["p"].is_number() {
                let p = l["p"].as_f64().expect("a number");
                same("odds", odds(p), text("odds"));
                same("two digits", js::number(two_digits(p)), text("short"));
            } else if l["order"].is_number() {
                same("order", (by_word(&text("a"), &text("b")) as i64).to_string(), l["order"].to_string());
            } else if l["check"].is_object() {
                let r: Check = serde_json::from_value(l["check"].clone()).expect("a check");
                same("state of check", state_of_check(&r), text("state"));
            } else if l["demo"].is_object() {
                let r: Outcome = serde_json::from_value(l["demo"].clone()).expect("a result");
                let links = Links { replays: "replays.html".into(), list: "FIXES.md".into(), script: "unsnag.js".into() };
                let patch = patch_of(&r);
                // How the threads run is in the long stories, which are missing here.
                let thread = js::re(r#"(class="thread" d=)"[^"]*""#, "g");
                same("html", thread.replace_all(&html(&r, &links), "$1").into(), thread.replace_all(&text("html"), "$1").into());
                same("markdown", markdown(&r), text("markdown"));
                same("patch", json::pretty(&patch, 2) + "\n", text("patch"));
                same("script", build(&patch.fixes, &patch.made), text("script"));
                same("state", state(&r), text("state"));
                same("briefly", json::text(&briefly(&r)), text("briefly"));
            } else {
                let r: Outcome = serde_json::from_value(l["r"].clone()).expect("a result");
                let file = |k: &str| l["files"][k].as_str().unwrap_or_default().to_string();
                let links = Links { replays: file("replays"), list: file("list"), script: file("script") };
                same("html", html(&r, &links), text("html"));
                same("markdown", markdown(&r), text("markdown"));
                same("state", state(&r), text("state"));
                same("briefly", json::text(&briefly(&r)), text("briefly"));
                same("patch", json::pretty(&patch_of(&r), 2), text("patch"));
                let runs: Value = replays(&r, MOST).iter().map(|t| json!([t.label, t.steps.len()])).collect();
                same("replays", runs.to_string(), l["replays"].to_string());
                _ = fs::remove_dir_all(&out);
                wait.block_on(save(&r, &Config { patch: out.join("a.patch.json"), out: out.clone(), ..Config::default() })).expect("files");
                let saved = l["saved"].as_object().expect("files");
                let mut names: Vec<_> = fs::read_dir(&out).expect("a folder").flatten().map(|f| name(&f.path())).collect();
                names.sort();
                same("names of the files", names.join(" "), saved.keys().cloned().collect::<Vec<_>>().join(" "));
                for (file, theirs) in saved {
                    let mine = fs::read_to_string(out.join(file)).unwrap_or_default();
                    let mine = if file == "replays.html" { sum(&mine) } else { mine };
                    same(file, mine, theirs.as_str().unwrap_or_default().into());
                }
            }
        }
        _ = fs::remove_dir_all(&out);
        for (what, list) in &wrong {
            println!("{what}: {} wrong, such as\n{}", list.len(), list.iter().take(3).cloned().collect::<Vec<_>>().join("\n"));
        }
        let bad: usize = wrong.values().map(Vec::len).sum();
        println!("{} of {all} the same", all - bad);
        assert_eq!(bad, 0);
    }
}
