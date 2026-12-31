//! What the fixes do inside a website, in a real browser.

mod site;

use pacenote::types::Kind;
use serde_json::{Value, json};
use site::{Look, open, open_at, page, page_with, run};

fn cards(names: &[&str]) -> String {
    let card = |n: &&str| {
        let name = if n.is_empty() { String::new() } else { format!("<h3>{n}</h3>") };
        format!(
            r#"<div class="card">{name}<div class="heart"></div><button class="add"><svg viewBox="0 0 9 9"><path d="M0 0h9"/></svg></button></div>"#
        )
    };
    page(&format!(r#"<h1>Shop</h1><div class="grid">{}</div>"#, names.iter().map(card).collect::<String>()))
}

#[test]
fn names_come_from_the_box_the_control_stands_in() {
    run(async {
        let fix = json!([{ "find": ".card .add", "set": { "aria-label": "Add {text:h3} to cart" }, "why": "x" }]);
        let p = open(&cards(&["Blue mug", "Green tea"]), fix).await;
        assert_eq!(p.attrs(".add", "aria-label").await, json!(["Add Blue mug to cart", "Add Green tea to cart"]));
        let nodes = p.index().await.unwrap().nodes;
        let names: Vec<_> = nodes.iter().filter(|n| n.k == Kind::Control).map(|n| format!("{} {}", n.r, n.n)).collect();
        assert_eq!(names, ["button Add Blue mug to cart", "button Add Green tea to cart"]);
        p.close().await;
    })
}

#[test]
fn a_name_is_never_taken_from_a_neighbour() {
    run(async {
        let p = open(&cards(&["Blue mug", ""]), json!([{ "find": ".card .add", "set": { "aria-label": "Add {text:h3} to cart" } }])).await;
        assert_eq!(p.attrs(".add", "aria-label").await, json!(["Add Blue mug to cart", null]));
        let why = p.report().await[1]["why"].to_string();
        assert!(why.contains("only there for another one"), "{why}");
        p.close().await;
    })
}

#[test]
fn states_follow_the_page_also_when_only_a_class_or_a_tick_changes() {
    run(async {
        let html = page_with(
            r#"<div class="chip on">S</div><div class="chip">M</div><label><input type="checkbox" hidden><span class="box"></span></label><p id="menu" style="display:none">Menu</p><div class="more">More</div>"#,
            Look {
                style: ".chip{cursor:pointer}",
                script: "document.querySelectorAll('.chip').forEach((c) => { c.onclick = () => { document.querySelector('.on').classList.remove('on'); c.classList.add('on'); }; }); document.querySelector('.more').onclick = () => { const m = document.getElementById('menu'); m.style.display = m.style.display ? '' : 'none'; };",
                ..Default::default()
            },
        );
        let fixes = json!([
            { "find": ".chip", "set": { "role": "radio", "aria-checked": "{is:.on}" } },
            { "find": ".box", "set": { "role": "checkbox", "aria-label": "Gift wrap", "aria-checked": "{value:input}" } },
            { "find": ".more", "set": { "role": "button", "aria-expanded": "{shown:#menu}" } },
        ]);
        let p = open(&html, fixes).await;
        assert_eq!(p.attrs(".chip", "aria-checked").await, json!(["true", "false"]));
        assert_eq!(p.attrs(".box", "aria-checked").await, json!(["false"]));
        assert_eq!(p.attrs(".more", "aria-expanded").await, json!(["false"]));
        let click = "document.querySelectorAll('.chip')[1].click(); document.querySelector('.box').click(); document.querySelector('.more').click();";
        p.eval(click).await.unwrap();
        p.wait().await;
        assert_eq!(p.attrs(".chip", "aria-checked").await, json!(["false", "true"]));
        assert_eq!(p.attrs(".box", "aria-checked").await, json!(["true"]));
        assert_eq!(p.attrs(".more", "aria-expanded").await, json!(["true"]));
        p.close().await;
    })
}

#[test]
fn new_and_redrawn_parts_get_their_names_too() {
    run(async {
        let script = "window.draw = (n) => { document.querySelector('ul').innerHTML = n.map((x) => '<li><span>' + x + '</span><b class=\"x\">✕</b></li>').join(''); }; draw(['one']);";
        let html = page_with("<ul></ul>", Look { script, ..Default::default() });
        let p = open(&html, json!([{ "find": "li .x", "set": { "role": "button", "aria-label": "Remove {text:span} ✕" } }])).await;
        assert_eq!(p.attrs(".x", "aria-label").await, json!(["Remove one ✕"]));
        p.eval("window.draw(['one', 'two'])").await.unwrap();
        p.wait().await;
        assert_eq!(p.attrs(".x", "aria-label").await, json!(["Remove one ✕", "Remove two ✕"]));
        p.close().await;
    })
}

#[test]
fn what_the_website_says_itself_always_counts_more() {
    run(async {
        let html = page(
            r#"<div class="a" role="link">Home</div><button class="b">Buy</button><button class="c"></button><div class="d"><a href="/x">In</a></div><h2 class="e">News</h2>"#,
        );
        let fixes = json!([
            { "find": ".a", "set": { "role": "button", "aria-label": "Go" } },
            { "find": ".b", "set": { "aria-label": "Purchase" } },
            { "find": ".c", "set": { "aria-label": "Open" } },
            { "find": ".d", "set": { "role": "button" } },
            { "find": ".e", "set": { "role": "button" } },
        ]);
        let p = open(&html, fixes).await;
        let report = p.report().await;
        // As in version 1, the last word about a fix counts.
        let why = |fix: u32| report.iter().rfind(|r| r["fix"] == fix).map(|r| r["why"].as_str().unwrap_or_default().to_string()).unwrap();
        assert!(why(0).contains("already given it the role link"), "{}", why(0));
        assert!(why(1).contains(r#"people read "Buy" here"#), "{}", why(1));
        assert_eq!(why(2), "");
        assert!(why(3).contains("other controls inside"), "{}", why(3));
        assert!(why(4).contains("role of its own"), "{}", why(4));
        p.eval("document.querySelector('.c').setAttribute('aria-label', 'Open the menu')").await.unwrap();
        p.wait().await;
        p.eval("document.body.append('x')").await.unwrap();
        p.wait().await;
        assert_eq!(p.attrs(".c", "aria-label").await, json!(["Open the menu"]));
        p.close().await;
    })
}

#[test]
fn off_leaves_no_trace_on_brings_it_back() {
    run(async {
        let body = r#"<div class="chip on" aria-label="">S</div><img src="data:," class="logo">"#;
        let fixes = json!([
            { "find": ".chip", "set": { "role": "button", "aria-label": "Size {text}", "aria-pressed": "{is:.on}" } },
            { "find": ".logo", "set": { "alt": "Shop" } },
        ]);
        let p = open(&page(body), fixes).await;
        let now = async || p.eval("document.body.innerHTML").await.unwrap();
        let on = now().await;
        assert!([r#"role="button""#, r#"alt="Shop""#].iter().all(|part| on.as_str().unwrap().contains(part)), "{on}");
        p.eval("window.unsnag.off()").await.unwrap();
        assert_eq!(now().await, Value::from(body));
        p.eval("document.body.append('x')").await.unwrap();
        p.wait().await;
        assert_eq!(p.attrs(".chip", "role").await, json!([null]));
        p.eval("document.body.lastChild.remove(); window.unsnag.on()").await.unwrap();
        assert_eq!(now().await, on);
        p.close().await;
    })
}

#[test]
fn a_control_inside_a_control_is_not_made_and_a_state_needs_a_fitting_role() {
    run(async {
        let html = page(r#"<div class="row"><span>Mail</span><i class="x"></i></div><div class="star"></div>"#);
        let fixes = json!([
            { "find": ".row", "set": { "role": "button" } },
            { "find": ".row .x", "set": { "role": "button", "aria-label": "Delete" } },
            { "find": ".star", "set": { "role": "button", "aria-label": "Star", "aria-checked": "{is:.on}" } },
        ]);
        let p = open(&html, fixes).await;
        assert_eq!(p.attrs(".row", "role").await, json!([null]));
        assert_eq!(p.attrs(".x", "role").await, json!(["button"]));
        assert_eq!(p.attrs(".star", "aria-checked").await, json!([null]));
        let report = json!(p.report().await).to_string();
        assert!(report.contains("aria-checked means nothing on a button"), "{report}");
        p.close().await;
    })
}

#[test]
fn flat_pages_without_boxes_numbers_and_words_for_a_state() {
    run(async {
        let html = page(r#"<b>Tea</b><i></i><b>Cake</b><i class="on"></i><div class="stars"><u></u><u></u><u></u></div>"#);
        let fixes = json!([
            { "find": "i", "set": { "role": "button", "aria-label": "{is:.on?Remove:Save} {before:b}" } },
            { "find": ".stars u", "set": { "role": "button", "aria-label": "Rate {index} of {count}" } },
        ]);
        let p = open(&html, fixes).await;
        assert_eq!(p.attrs("i", "aria-label").await, json!(["Save Tea", "Remove Cake"]));
        assert_eq!(p.attrs("u", "aria-label").await, json!(["Rate 1 of 3", "Rate 2 of 3", "Rate 3 of 3"]));
        p.close().await;
    })
}

#[test]
fn fixes_only_work_on_the_pages_they_are_for() {
    run(async {
        let fix = json!([{ "page": "/shop/*", "find": "button", "set": { "aria-label": "Buy" } }]);
        let html = page("<button></button>");
        let a = open_at(&html, fix.clone(), "/shop/7?x=1", true).await;
        let b = open_at(&html, fix, "/blog", true).await;
        assert_eq!([a.attrs("button", "aria-label").await, b.attrs("button", "aria-label").await], [json!(["Buy"]), json!([null])]);
        a.close().await;
        b.close().await;
    })
}
