//! Two promises, checked on every kept page: people do not notice the fixes,
//! and the fixes do not break any rule for accessible websites.

use crate::app::side_by_side;
use crate::fix::{Axe, Note};
use crate::inside;
use crate::patch::Fix;
use crate::states::{Frozen, State, States};
use indexmap::IndexMap;
use pacenote::engine::{Browser, Engine, Launch, Page, find_chrome};
use pacenote::{Result, js};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use std::slice::from_ref;
use std::sync::Arc;

fn cut(s: &str, n: usize) -> String {
    if js::len(s) > n { format!("{}…", js::slice(s, 0, n - 1)) } else { s.to_string() }
}

/// Which fix on its own does it? `test` returns what can be seen then, or an empty text.
async fn culprits<'a, T>(fixes: &'a [Fix], test: impl Fn(&'a Fix) -> T) -> Result<Vec<(usize, String)>>
where
    T: Future<Output = Result<String>>,
{
    let found = side_by_side(fixes.iter().map(test), 6).await?;
    Ok(found.into_iter().enumerate().filter(|(_, what)| !what.is_empty()).collect())
}

async fn looks(page: &Page) -> Result<Vec<String>> {
    Ok(serde_json::from_value(page.eval_with(inside::LOOKS, json!([])).await?)?)
}

/// Loads the page once, looks at it, takes the fixes away and looks again.
async fn differs(page: Page) -> Result<String> {
    let rules: Vec<String> = serde_json::from_value(page.eval_with(inside::STYLED, json!([])).await?)?;
    let on = looks(&page).await?;
    page.eval("window.unsnag.off()").await?;
    let off = looks(&page).await?;
    if let Some(rule) = rules.into_iter().next() {
        return Ok(rule);
    }
    let at = (0..on.len()).find(|&i| off.get(i) != Some(&on[i]));
    let what = |i: usize| off.get(i).and_then(|x| x.split('|').next()).unwrap_or_default();
    Ok(at.map_or_else(String::new, |i| format!("an element looks different: {}", cut(what(i), 40))))
}

/// The pictures of these pages with some fixes
async fn shots(browser: &Browser, pages: &[Arc<State>], fixes: &[Fix]) -> Result<Vec<Vec<u8>>> {
    let shot = |p: Page, _| async move { p.screenshot().await };
    States::open(browser, pages, shot, Frozen { fixes, calm: true, ..Frozen::default() }).await
}

/// Compares every page with and without the fixes: all styles and boxes, the style rules that look at
/// names, roles and states, and, if Chrome is on this computer, the picture of the page, dot by dot.
/// `pictures`: Chrome, see `painter`.
pub async fn same_look(browser: &Browser, pages: &[Arc<State>], fixes: &[Fix], pictures: Option<&Browser>) -> Result<Vec<Note>> {
    let mut out: Vec<Note> = Vec::new();
    if fixes.is_empty() {
        return Ok(out);
    }
    let mut add = |who: Vec<(usize, String)>, page: &State| {
        for (fix, what) in who {
            if !out.iter().any(|o| o.fix == fix) {
                let text = format!("people would notice it on {}: {what}", page.path);
                out.push(Note { fix, text, hard: true, attr: None });
            }
        }
    };
    let found = States::open(browser, pages, |p, _| differs(p), Frozen { fixes, calm: true, ..Frozen::default() }).await?;
    for (page, _) in pages.iter().zip(found).filter(|(_, what)| !what.is_empty()) {
        let alone = |f| async move {
            let o = Frozen { fixes: from_ref(f), calm: true, ..Frozen::default() };
            Ok(States::open(browser, from_ref(page), |p, _| differs(p), o).await?.concat())
        };
        add(culprits(fixes, alone).await?, page);
    }
    if let Some(chrome) = pictures {
        let on = shots(chrome, pages, fixes).await?;
        let off = shots(chrome, pages, &[]).await?;
        for (k, page) in pages.iter().enumerate().filter(|(k, _)| on[*k] != off[*k]) {
            // A picture can come out different by itself. Only what is different twice counts.
            let one = from_ref(page);
            let plain = &shots(chrome, one, &[]).await?;
            if shots(chrome, one, fixes).await? == *plain {
                continue;
            }
            let alone = |f| async move {
                let same = shots(chrome, one, from_ref(f)).await? == *plain;
                Ok(if same { String::new() } else { "the picture of the page is a different one".into() })
            };
            add(culprits(fixes, alone).await?, &pages[k]);
        }
    }
    Ok(out)
}

/// Chrome for comparing pictures, if there is one on this computer.
pub async fn painter() -> Option<Browser> {
    find_chrome()?;
    Browser::launch(Launch { browser: Some(Engine::Chrome), ..Launch::default() }).await.ok()
}

/// Contrast is a matter of color, and no fix can change a color.
const RUN: &str = r"async () => {
  const r = await window.axe.run(document, { runOnly: ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'best-practice'], rules: { 'color-contrast': { enabled: false } }, resultTypes: ['violations'] });
  return r.violations.flatMap((v) => v.nodes.map((n) => ({ rule: v.id, help: v.help, at: n.target.join(' '), why: (n.failureSummary || '').split('\n').slice(1, 3).map((l) => l.trim()).join('; '), html: n.html.slice(0, 200) })));
}";

/// Which fixes have to do with the element: they set something on it, or on what is around it or inside it.
const WHO: &str = r"(list) => {
  const did = window.unsnag ? window.unsnag.check().filter((c) => c.el && !c.why) : [];
  return list.map((at) => { let el; try { el = document.querySelector(at); } catch { /* not a plain selector */ } if (!el) return []; const own = did.filter((c) => c.el === el); const near = own.length ? own : did.filter((c) => c.el.contains(el) || el.contains(c.el)); return [...new Set(near.map((c) => c.fix))]; });
}";

/// Something that breaks a rule
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
struct Breach {
    rule: String,
    help: String,
    at: String,
    why: String,
    html: String,
}

/// What axe-core has found on one page: with the fixes, without them, and which fixes have to do with each of the first.
type Found = (Vec<Breach>, Vec<Breach>, Vec<Vec<i64>>);

async fn examined(p: Page, fixed: bool) -> Result<Found> {
    p.eval(inside::AXE).await?;
    let on: Vec<Breach> = serde_json::from_value(p.eval_with(RUN, json!([])).await?)?;
    let at: Vec<&str> = on.iter().map(|v| v.at.as_str()).collect();
    let who = serde_json::from_value(p.eval_with(WHO, json!([at])).await?)?;
    if !fixed {
        return Ok((on.clone(), on, who));
    }
    p.eval("window.unsnag.off()").await?;
    let off = serde_json::from_value(p.eval_with(RUN, json!([])).await?)?;
    Ok((on, off, who))
}

/// What came of `rules`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Broken {
    pub notes: Vec<Note>,
    pub axe: Axe,
}

/// Runs axe-core, the checker most tools use, with and without the fixes.
pub async fn rules(browser: &Browser, pages: &[Arc<State>], fixes: &[Fix]) -> Result<Broken> {
    let fixed = !fixes.is_empty();
    let found = States::open(browser, pages, |p, _| examined(p, fixed), Frozen { fixes, ..Frozen::default() }).await?;
    let mut notes: IndexMap<(usize, &str), Note> = IndexMap::new();
    for (on, off, who) in &found {
        let old: HashSet<(&str, &str)> = off.iter().map(|v| (v.rule.as_str(), v.at.as_str())).collect();
        for (v, who) in on.iter().zip(who).filter(|(v, _)| !old.contains(&(v.rule.as_str(), v.at.as_str()))) {
            for fix in who.iter().filter_map(|&fix| usize::try_from(fix).ok()) {
                notes.entry((fix, &v.rule)).or_insert_with(|| {
                    let text =
                        format!("it breaks a rule for accessible websites ({}): {}. {}. The element is {}", v.rule, v.help, v.why, v.html);
                    Note { fix, text, hard: true, attr: None }
                });
            }
        }
    }
    let axe = Axe { before: found.iter().map(|f| f.1.len()).sum(), after: found.iter().map(|f| f.0.len()).sum() };
    Ok(Broken { notes: notes.into_values().collect(), axe })
}
