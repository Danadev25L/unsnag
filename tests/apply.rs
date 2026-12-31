//! Fixes written into HTML files.

mod site;

use serde_json::json;
use site::{browser, fixes, run};
use std::fs;
use unsnag::apply::{Put, apply, lasting, put, tags};

#[test]
fn all_start_tags_are_found_and_nothing_that_only_looks_like_one() {
    let html = r#"<!DOCTYPE html><!-- <b class="no"> --><HTML lang=en><head><script>if (a<b) "<i>"</script><style>a>b{}</style><title><u></title></head>
<body data-x='a > b'><img src=a.png alt/><input disabled value = "1 < 2" ><p
 class="x">1 < 2 <br/></P><textarea><s></textarea><a href=/x/>go</a><button>"#;
    let all = tags(html);
    let names: Vec<_> = all.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["html", "head", "script", "style", "title", "body", "img", "input", "p", "br", "textarea", "a", "button"]);
    let tag = |name: &str| all.iter().find(|t| t.name == name).unwrap();
    let attrs: Vec<_> = tag("input").attrs.iter().map(|a| &html[a.from..a.to]).collect();
    assert_eq!(attrs, ["disabled", r#"value = "1 < 2""#]);
    let with = |name: &str, attr: &str, now: &str| put(html, &[Put { at: tag(name).from, attr, now }]);
    assert!(with("img", "alt", r#"A "big" <cat> & co"#).contains(r#"<img src=a.png alt="A &quot;big&quot; &lt;cat> &amp; co"/>"#));
    assert!(with("button", "aria-label", "Close").ends_with(r#"<button aria-label="Close">"#));
    assert!(with("a", "role", "button").contains(r#"<a href=/x/ role="button">go"#));
    // Files that end in the middle of something
    for (html, expected) in [("<a", 1), ("<a b='", 1), ("<script>", 1), ("<!-- <a>", 0), ("<é><a é=ß>Ü<b", 2), ("a <", 0), ("", 0)] {
        assert_eq!(tags(html).len(), expected, "{html}");
    }
}

#[test]
fn only_what_is_always_true_can_be_written_down() {
    let one = |set| lasting(&fixes(json!([{ "find": "a", "set": set }]))[0]);
    assert!(one(json!({ "role": "button", "aria-label": "Add {text:h3} ({index} of {count})" })));
    assert!(!one(json!({ "role": "checkbox", "aria-checked": "{is:.on}" })));
    assert!(!one(json!({ "aria-label": "{is:.on?Stop:Start}" })));
}

#[test]
fn the_names_go_into_exactly_the_right_tags_and_no_other_character_changes() {
    run(async {
        let dir = std::env::temp_dir().join(format!("unsnag-apply-{}", std::process::id()));
        let write = |name: &str, data: &[u8]| {
            fs::create_dir_all(dir.join(name).parent().unwrap()).unwrap();
            fs::write(dir.join(name), data).unwrap();
        };
        let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
        let card = |name: &str| {
            format!(
                "\t<div class=card>\r\n\t\t<h3>{name}</h3><button class=\"ib\"\tdata-id=1 ><svg><path d=\"M0 0\"/></svg></button><img src=\"{name}.png\" alt=\"\">\r\n\t</div>\r\n"
            )
        };
        let shop = format!(
            "\u{feff}<!doctype html>\r\n<HTML><head><meta charset=utf-8><title>Shop</title><script>document.addEventListener('DOMContentLoaded', () => {{ document.body.innerHTML = 'gone' }})</script></head>\r\n<body>\r\n<table><tr><td class=\"day\">1</td></tr></table>\r\n{}{}<div class=\"sw\"></div></body></HTML>\r\n",
            card("Käse & Brot"),
            card("Tee")
        );
        write("shop/index.html", shop.as_bytes());
        write("about.html", br#"<title>About</title><button class="ib"></button>"#);
        write("old.html", b"<title>Gr\xfc\xdfe</title><button class=\"ib\"></button>");
        write("node_modules/x.html", br#"<button class="ib"></button>"#);
        // A name with signs that mean something else in an address
        write("100% #1?.html", br#"<button class="odd"></button>"#);
        let list = fixes(json!([
            { "page": "/shop/", "find": ".card .ib", "set": { "aria-label": "Add {text:h3} to the cart" } },
            { "page": "/shop/", "find": ".card img", "set": { "alt": "{text:h3}" } },
            { "page": "/shop/", "find": ".day", "set": { "role": "button" } },
            { "page": "/about", "find": ".ib", "set": { "aria-label": "Close \"About\"" } },
            { "find": ".sw", "set": { "role": "switch", "aria-checked": "{is:.on}" } },
            { "find": ".nothing", "set": { "aria-label": "Nothing" } },
            { "find": ".odd", "set": { "aria-label": "Odd" } },
        ]));
        let b = browser().await;
        let plan = apply(&dir, &list, &b, false).await.unwrap();
        assert_eq!(read("shop/index.html"), shop, "without write nothing changes");
        let files: Vec<_> = plan.files.iter().map(|f| (f.file.as_str(), f.changes.len())).collect();
        assert_eq!(files, [("100% #1?.html", 1), ("about.html", 1), ("shop/index.html", 5)]);
        assert_eq!(plan.odd, ["old.html"]);
        assert_eq!((plan.left, plan.unused), (vec![list[4].clone()], vec![list[5].clone()]));
        let changes = &plan.files[2].changes;
        assert_eq!(changes.iter().find(|c| c.attr == "alt").unwrap().was.as_deref(), Some(""));
        let day = changes.iter().find(|c| c.attr == "role").unwrap();
        assert_eq!((day.line, day.tag.as_str(), day.was.as_ref()), (4, r#"<td class="day">"#, None));

        apply(&dir, &list, &b, true).await.unwrap();
        let now = read("shop/index.html");
        for part in [
            "<button class=\"ib\"\tdata-id=1 aria-label=\"Add Käse &amp; Brot to the cart\" ><svg>",
            r#"<img src="Tee.png" alt="Tee">"#,
            r#"<td class="day" role="button">1</td>"#,
        ] {
            assert!(now.contains(part), "{part}: {now}");
        }
        let names = regex::Regex::new(r#" (aria-label|role)="[^"]*""#).unwrap();
        let alts = regex::Regex::new(r#"alt="[^"]+""#).unwrap();
        assert_eq!(alts.replace_all(&names.replace_all(&now, ""), r#"alt="""#), shop);
        assert_eq!(read("about.html"), r#"<title>About</title><button class="ib" aria-label="Close &quot;About&quot;"></button>"#);
        // A second time there is nothing left to do.
        assert!(apply(&dir, &list, &b, false).await.unwrap().files.is_empty());
        fs::remove_dir_all(&dir).unwrap();
    })
}
