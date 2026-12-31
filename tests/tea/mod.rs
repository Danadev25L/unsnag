//! A tea shop that visitors get stuck in, and a scripted visitor who does. Used by the tests only, next to `mod site;`.

use crate::site::{self, Look, Site, browser, page_with, scripted};
use pacenote::ai::Question;
use pacenote::js;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use unsnag::app::App;
use unsnag::config::complete;
use unsnag::states::States;
use unsnag::visit::{Errand, Visit, visit};

pub const GOAL: &str = "Put the green tea into the cart";
/// It is done when this can be read.
pub const DONE: &str = "Green tea is in the cart";

pub fn icon(d: &str) -> String {
    format!("<svg viewBox=\"0 0 9 9\"><path d=\"{d}\"/></svg>")
}

pub fn card(name: &str) -> String {
    let (heart, add) = (icon("M1 1h7"), icon("M4 1v7"));
    format!("<div class=\"card\"><h3>{name}</h3><span class=\"heart\">{heart}</span><button class=\"add\">{add}</button></div>")
}

/// Hearts are switches, and only their color says so. The buttons have no names.
pub async fn shop() -> Site {
    let body = format!(
        "<h1>Tea</h1><nav><a href=\"/about\">{}</a></nav>{}{}<p>Nothing in the cart</p><button class=\"del\">{}</button>",
        icon("M2 2l5 5"),
        card("Green tea"),
        card("Black tea"),
        icon("M1 8h7")
    );
    let style = ".heart,.add{cursor:pointer;display:inline-block;width:20px;height:20px}.heart.on{color:red}";
    let script = "document.addEventListener('click', (e) => { const h = e.target.closest('.heart'), a = e.target.closest('.add'), d = e.target.closest('.del'); if (h) h.classList.toggle('on'); if (a) document.querySelector('p').textContent = a.closest('.card').querySelector('h3').textContent + ' is in the cart'; if (d) fetch('/clear', { method: 'DELETE' }); });";
    let about = page_with("<h1>About us</h1><a href=\"/\">Tea</a>", Look { title: "About", ..Look::default() });
    let tea = page_with(&body, Look { title: "Tea shop", style, script });
    site::site().page("/", tea).page("/about", about).page("DELETE /clear", "ok").start().await
}

/// Lets a scripted visitor onto the site, and keeps what it saw. `done`: the text that says that it worked
pub async fn trip(site: &str, script: impl Fn(&Question) -> Value + Send + Sync + 'static, done: &str) -> (Arc<States>, App, Visit) {
    let task = json!({ "name": "tea", "goal": GOAL, "done": { "text": done } });
    let config = complete(&json!({ "site": site, "tasks": [task] }), Path::new("."), false, "").unwrap();
    let (task, app, states) = (config.tasks[0].clone(), App::new(config), Arc::new(States::default()));
    let judge = scripted(|_| json!({ "ok": true, "why": "" }));
    let browser = browser().await;
    let v = visit(Errand { states: Some(states.clone()), ..Errand::new(&browser, &app, &task, scripted(script), judge) }).await.unwrap();
    (states, app, v)
}

/// Boxes have a ref too. What can be pressed shows a hand.
fn number(text: &str, line: &str) -> String {
    let hand = if line.contains("generic") { r" \[cursor=pointer\]" } else { "" };
    js::re(&format!(r"{line}[^\n]*\[ref=(\d+)\]{hand}"), "").captures(text).unwrap()[1].into()
}

/// Presses the heart twice, because nothing in the text tells that it worked, and then takes the button.
pub fn curious() -> impl Fn(&Question) -> Value + Send + Sync + 'static {
    let n = AtomicUsize::new(0);
    move |q| match n.fetch_add(1, Ordering::Relaxed) {
        0 | 1 => json!(format!("click {}", number(&q.text, "- generic"))),
        2 => json!(format!("click {}", number(&q.text, "- button"))),
        _ => json!("done it is in the cart"),
    }
}
