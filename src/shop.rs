//! Loose Ends, a small shop for people who mend their clothes. It is the demo of Unsnag.
//!
//! It looks fine and works fine for people with a mouse. But like many real websites it was built
//! without thinking of anybody who cannot see it: buttons are pictures without names, colours are
//! empty boxes, switches only change their colour, and the way to delete something only shows up
//! under the mouse. All of that is on purpose.
//!
//! ```text
//! unsnag demo-shop --port 4000
//! ```

use crate::report::safe;
use crate::web::{Body, Handler, Server, answer, read};
use hyper::body::Incoming;
use hyper::{Method, Request, Response};
use pacenote::js::{self, to_number};
use pacenote::{Error, Result};
use serde::Serialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::{Arc, Mutex, PoisonError};
use url::form_urlencoded;

const STYLE: &str = include_str!("../demo/shop.css");
/// Runs in the browser
const CLIENT: &str = include_str!("../demo/shop.js");

// ------------------------------------------------------------------- the goods

const COLORS: [(&str, &str); 6] =
    [("tomato", "#e4472f"), ("navy", "#27457e"), ("moss", "#7d9a3c"), ("chalk", "#f1f4ee"), ("plum", "#7a3b69"), ("brass", "#d9a62b")];

struct Item {
    id: u32,
    name: &'static str,
    price: f64,
    pic: fn(&str) -> String,
    colors: &'static [&'static str],
    sizes: &'static [&'static str],
    about: &'static str,
    care: &'static str,
}

#[rustfmt::skip]
const ITEMS: [Item; 9] = [
    Item { id: 1, name: "Darning wool", price: 3.2, pic: ball, colors: &["tomato", "moss", "navy"], sizes: &["10 m", "25 m"], about: "Soft wool for heels and elbows.", care: "Wash at 30 degrees, wool programme." },
    Item { id: 2, name: "Shirt buttons", price: 2.5, pic: button, colors: &["chalk", "navy"], sizes: &["9 mm", "11 mm", "15 mm"], about: "Eight buttons with four holes.", care: "Do not iron." },
    Item { id: 3, name: "Coat buttons", price: 6.9, pic: button, colors: &["brass", "plum"], sizes: &["20 mm", "28 mm"], about: "Four heavy buttons for coats.", care: "Dry clean only." },
    Item { id: 4, name: "Strong thread", price: 4.1, pic: spool, colors: &["navy", "tomato", "chalk", "moss"], sizes: &["100 m", "300 m"], about: "For jeans, bags and tents.", care: "Wash at 60 degrees." },
    Item { id: 5, name: "Silk thread", price: 5.4, pic: spool, colors: &["plum", "chalk"], sizes: &["50 m"], about: "Thin and shiny, for seams that must not show.", care: "Wash by hand, cold." },
    Item { id: 6, name: "Iron-on patch", price: 3.8, pic: patch, colors: &["moss", "navy", "tomato"], sizes: &["Small", "Large"], about: "Holds after two minutes under the iron.", care: "Wash inside out at 40 degrees." },
    Item { id: 7, name: "Trouser zip", price: 2.9, pic: zip, colors: &["navy", "brass"], sizes: &["12 cm", "18 cm"], about: "With metal teeth.", care: "Close it before washing." },
    Item { id: 8, name: "Darning mushroom", price: 9.5, pic: mushroom, colors: &["tomato", "chalk"], sizes: &["One size"], about: "Beech wood. Holds the hole open while you darn it.", care: "Wipe with a damp cloth." },
    Item { id: 9, name: "Hem tape", price: 1.9, pic: tape, colors: &["chalk", "plum"], sizes: &["3 m", "10 m"], about: "Shortens trousers without a needle.", care: "Wash at 40 degrees." },
];
const VOUCHERS: [(&str, f64); 2] = [("MEND10", 10.0), ("FIRSTSTITCH", 15.0)];
const REPAIRS: [&str; 4] = ["New zip", "Hole in knitwear", "Shorten trousers", "Lining of a coat"];
/// Today never changes here, so that every try finds the same calendar.
const TODAY: &str = "2027-01-11";
const TAKEN: [&str; 7] = ["2027-01-13", "2027-01-19", "2027-01-20", "2027-01-28", "2027-02-03", "2027-02-04", "2027-02-16"];
const SORTS: [&str; 4] = ["New first", "Price, low to high", "Price, high to low", "By name"];

#[derive(Serialize)]
struct Line {
    id: u32,
    color: String,
    size: String,
    n: i64,
}

#[derive(Serialize)]
struct Booking {
    day: String,
    time: String,
    kind: String,
}

#[derive(Serialize)]
struct Settings {
    news: bool,
    sms: bool,
    dark: bool,
}

#[derive(Serialize)]
struct Address {
    id: u32,
    name: &'static str,
    street: &'static str,
}

/// Everything a visitor can change
#[derive(Serialize)]
struct State {
    bag: Vec<Line>,
    saved: Vec<u32>,
    gift: bool,
    voucher: String,
    stars: BTreeMap<u32, u32>,
    bookings: Vec<Booking>,
    settings: Settings,
    language: String,
    filter: String,
    sort: String,
    addresses: Vec<Address>,
    main: u32,
}

impl Default for State {
    fn default() -> State {
        let line = |id, color: &str, size: &str, n| Line { id, color: color.into(), size: size.into(), n };
        State {
            bag: vec![line(7, "navy", "18 cm", 1), line(9, "chalk", "3 m", 2)],
            saved: vec![5],
            gift: false,
            voucher: String::new(),
            stars: BTreeMap::new(),
            bookings: Vec::new(),
            settings: Settings { news: true, sms: false, dark: false },
            language: "English".into(),
            filter: String::new(),
            sort: "New first".into(),
            addresses: vec![
                Address { id: 1, name: "Home", street: "12 Canal Street, Leeds" },
                Address { id: 2, name: "Work", street: "3 Mill Lane, York" },
                Address { id: 3, name: "Parents", street: "40 Harbour Road, Whitby" },
            ],
            main: 1,
        }
    }
}

// ---------------------------------------------------------------- the drawings

fn ball(c: &str) -> String {
    format!(
        r##"<circle cx="60" cy="62" r="40" fill="{c}"/><path d="M24 50q36-30 72 4M22 66q38-34 75 8M30 84q30-34 62 0M44 28q-18 34 6 72M70 24q-30 40 4 76" fill="none" stroke="#0003" stroke-width="3"/><path d="M92 86q20 10 14 24" fill="none" stroke="{c}" stroke-width="4"/>"##
    )
}

fn button(c: &str) -> String {
    let holes: String = [(50, 50), (70, 50), (50, 70), (70, 70)]
        .iter()
        .map(|(x, y)| format!(r##"<circle cx="{x}" cy="{y}" r="5" fill="#0b2b23"/>"##))
        .collect();
    format!(
        r##"<circle cx="60" cy="60" r="42" fill="{c}"/><circle cx="60" cy="60" r="31" fill="none" stroke="#0003" stroke-width="4"/>{holes}"##
    )
}

fn spool(c: &str) -> String {
    format!(
        r##"<rect x="30" y="16" width="60" height="12" rx="3" fill="#c98f52"/><rect x="38" y="28" width="44" height="62" fill="{c}"/><path d="M38 38h44M38 48h44M38 58h44M38 68h44M38 78h44" stroke="#0002" stroke-width="3"/><rect x="30" y="90" width="60" height="12" rx="3" fill="#c98f52"/>"##
    )
}

fn patch(c: &str) -> String {
    format!(
        r##"<rect x="22" y="22" width="76" height="76" rx="10" fill="{c}" transform="rotate(-7 60 60)"/><rect x="30" y="30" width="60" height="60" rx="6" fill="none" stroke="#fff9" stroke-width="3" stroke-dasharray="7 5" transform="rotate(-7 60 60)"/>"##
    )
}

fn zip(c: &str) -> String {
    format!(
        r##"<path d="M46 12h28v96H46z" fill="{c}"/><path d="M60 14v92" stroke="#e9d9a0" stroke-width="8" stroke-dasharray="3 3"/><rect x="52" y="34" width="16" height="20" rx="4" fill="#d9a62b"/><rect x="57" y="52" width="6" height="22" rx="3" fill="#d9a62b"/>"##
    )
}

fn mushroom(c: &str) -> String {
    format!(r##"<path d="M18 58a42 36 0 0 1 84 0z" fill="{c}"/><path d="M52 58h16l5 46H47z" fill="#c98f52"/>"##)
}

fn tape(c: &str) -> String {
    format!(
        r##"<circle cx="56" cy="58" r="38" fill="{c}"/><circle cx="56" cy="58" r="15" fill="#17493c"/><path d="M56 96h50v-10H72" fill="{c}"/>"##
    )
}

const HEART: &str = r#"<path d="M12 20.5 3.8 12.4a5 5 0 0 1 7.1-7l1.1 1.1 1.1-1.1a5 5 0 0 1 7.1 7z"/>"#;
const BAG: &str = r#"<path d="M5 8h14l1 13H4z"/><path d="M8.5 10.5V7a3.5 3.5 0 0 1 7 0v3.5"/>"#;
const PLUS: &str = r#"<path d="M12 5v14M5 12h14"/>"#;
const MINUS: &str = r#"<path d="M5 12h14"/>"#;
const LEFT: &str = r#"<path d="m15 5-7 7 7 7"/>"#;
const RIGHT: &str = r#"<path d="m9 5 7 7-7 7"/>"#;
const CROSS: &str = r#"<path d="M6 6l12 12M18 6 6 18"/>"#;
const GO: &str = r#"<path d="M4 12h15M13 6l6 6-6 6"/>"#;
const DOTS: &str = r#"<path d="M12 5v.01M12 12v.01M12 19v.01"/>"#;
const GEAR: &str = r#"<circle cx="12" cy="12" r="3.2"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.2 2.2M16.2 16.2l2.2 2.2M18.4 5.6l-2.2 2.2M7.8 16.2l-2.2 2.2"/>"#;
const STAR: &str = r#"<path d="m12 3.5 2.6 5.5 6 .8-4.4 4.2 1.1 6L12 17l-5.300 3 1.1-6L3.400 9.800l6-.8z"/>"#;

fn icon(drawing: &str) -> String {
    button_icon(drawing, "")
}

/// `more`: attributes of its own, for a picture that is a button at the same time
fn button_icon(drawing: &str, more: &str) -> String {
    let more = if more.is_empty() { String::new() } else { format!(" {more}") };
    format!(
        r#"<svg{more} viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">{drawing}</svg>"#
    )
}

fn money(n: f64) -> String {
    format!("${}", js::fixed(n, 2))
}

/// ` on` for what is on
fn on(yes: bool, word: &'static str) -> &'static str {
    if yes { word } else { "" }
}

fn item(id: f64) -> Option<&'static Item> {
    ITEMS.iter().find(|x| f64::from(x.id) == id)
}

fn picture(x: &Item, color: &str) -> String {
    let paint = COLORS.iter().find(|(name, _)| *name == color).map_or("undefined", |(_, c)| c);
    format!(r#"<svg viewBox="0 0 120 120">{}</svg>"#, (x.pic)(paint))
}

// ------------------------------------------------------------------ the calendar

/// Days since 1970 of the first day of a month. Months below 1 and above 12 belong to the years around it.
fn first_day(year: i64, month: i64) -> i64 {
    let (y, m) = (year + (month - 1).div_euclid(12), (month - 1).rem_euclid(12) + 1);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let of_era = y - era * 400;
    let of_year = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

/// 0 is a Sunday
fn weekday(day: i64) -> i64 {
    (day + 4).rem_euclid(7)
}

/// `2027-02` some months further
fn further(year: i64, month: i64, by: i64) -> String {
    let all = year * 12 + month - 1 + by;
    format!("{:04}-{:02}", all.div_euclid(12), all.rem_euclid(12) + 1)
}

const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// `February 2027`, and with a day `9 February 2027`
fn spoken(iso: &str) -> String {
    let parts: Vec<i64> = iso.split('-').map(|x| x.parse().unwrap_or(0)).collect();
    let month = parts.get(1).and_then(|m| MONTHS.get((m - 1) as usize)).unwrap_or(&"");
    let day = parts.get(2).map_or(String::new(), |d| format!("{d} "));
    format!("{day}{month} {}", parts[0])
}

// ------------------------------------------------------------------- the pages

/// What stands behind the `?`
struct Query(Vec<(String, String)>);

impl Query {
    fn new(text: &str) -> Query {
        Query(form_urlencoded::parse(text.trim_start_matches('?').as_bytes()).into_owned().collect())
    }
    /// Empty if it is not there. That is the same for this shop.
    fn get(&self, key: &str) -> &str {
        self.0.iter().find(|(k, _)| k == key).map_or("", |(_, v)| v)
    }
}

/// The title and what stands in `<main>`
type Page = (String, String);

impl State {
    fn page(&self, path: &str, q: &Query) -> Option<Page> {
        match path {
            "/" => Some(self.goods()),
            "/bag" => Some(self.own_bag()),
            "/saved" => Some(self.later()),
            "/repairs" => Some(self.repairs(q)),
            "/settings" => Some(self.choices(q)),
            _ => {
                let id = path.strip_prefix("/item/").filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))?;
                item(to_number(id)).map(|x| self.item(x, q))
            }
        }
    }

    fn count(&self) -> String {
        self.bag.iter().map(|l| l.n).sum::<i64>().to_string()
    }

    fn heart(&self, x: &Item) -> String {
        format!(r#"<div class="ib{}" data-do="save" data-id="{}">{}</div>"#, on(self.saved.contains(&x.id), " on"), x.id, icon(HEART))
    }

    fn goods(&self) -> Page {
        let mut list: Vec<&Item> = ITEMS.iter().filter(|x| self.filter.is_empty() || x.colors.contains(&self.filter.as_str())).collect();
        match self.sort.as_str() {
            "Price, low to high" => list.sort_by(|a, b| a.price.total_cmp(&b.price)),
            "Price, high to low" => list.sort_by(|a, b| b.price.total_cmp(&a.price)),
            "By name" => list.sort_by_key(|x| x.name.to_lowercase()),
            _ => {}
        }
        let mut dots = String::new();
        for (name, c) in COLORS {
            let _ = write!(
                dots,
                r#"<div class="dot{}" style="background:{c}" data-do="filter" data-color="{name}"></div>"#,
                on(self.filter == name, " on")
            );
        }
        let sorts: String = SORTS.iter().map(|s| format!(r#"<div data-do="sort" data-v="{s}">{s}</div>"#)).collect();
        let mut cards = String::new();
        for x in list {
            let color = if self.filter.is_empty() { x.colors[0] } else { &self.filter };
            let _ = write!(
                cards,
                r#"<div class="card">{}<h3><a href="/item/{}">{}</a></h3><p>{}</p><div class="tools">{}<button class="ib" data-do="add" data-id="{}">{}</button></div></div>"#,
                picture(x, color),
                x.id,
                x.name,
                money(x.price),
                self.heart(x),
                x.id,
                icon(BAG)
            );
        }
        let main = format!(
            "<h1>Everything for mending</h1>\n<div class=\"bar\">{dots}\n<div class=\"drop\" data-do=\"open\"><span>{}</span><div class=\"list\">{sorts}</div></div></div>\n<div class=\"grid\">{cards}</div>",
            self.sort
        );
        ("Everything for mending".into(), main)
    }

    fn item(&self, x: &Item, q: &Query) -> Page {
        let or = |key: &str, other: &str| safe(if q.get(key).is_empty() { other } else { q.get(key) });
        let (color, size, tab) = (or("color", x.colors[0]), or("size", x.sizes[0]), or("tab", "about"));
        let n = Some(to_number(q.get("n"))).filter(|n| n.fract() == 0.0 && *n != 0.0).unwrap_or(1.0);
        let stars = self.stars.get(&x.id).copied().unwrap_or(0);
        let mut out = format!(
            "<div class=\"two\"><div class=\"big\">{}</div><div><h1>{}</h1><p>{}</p>\n<div class=\"bar\">",
            picture(x, &color),
            x.name,
            money(x.price)
        );
        for c in x.colors {
            let paint = COLORS.iter().find(|(name, _)| name == c).map_or("", |(_, p)| p);
            let _ = write!(
                out,
                r#"<div class="dot{}" style="background:{paint}" data-do="pick" data-k="color" data-v="{c}"></div>"#,
                on(*c == color, " on")
            );
        }
        out.push_str("</div>\n<div class=\"bar\">");
        for s in x.sizes {
            let _ = write!(out, r#"<span class="chip{}" data-do="pick" data-k="size" data-v="{s}">{s}</span>"#, on(*s == size, " on"));
        }
        let _ = write!(
            out,
            "</div>\n<div class=\"bar\"><div class=\"step\"><div class=\"ib\" data-do=\"pick\" data-k=\"n\" data-v=\"{}\">{}</div><span>{n}</span><div class=\"ib\" data-do=\"pick\" data-k=\"n\" data-v=\"{}\">{}</div></div>\n",
            (n - 1.0).max(1.0),
            icon(MINUS),
            n + 1.0,
            icon(PLUS)
        );
        let _ = write!(
            out,
            "<button class=\"go\" data-do=\"add\" data-id=\"{}\" data-color=\"{color}\" data-size=\"{size}\" data-n=\"{n}\">Add to bag</button>{}</div>\n<div class=\"stars\">",
            x.id,
            self.heart(x)
        );
        for k in 1..=5 {
            out.push_str(&button_icon(
                STAR,
                &format!(r#"data-do="rate" data-id="{}" data-n="{k}"{}"#, x.id, on(k <= stars, r#" class="full""#)),
            ));
        }
        out.push_str("</div>\n<div class=\"tabs\">");
        for (k, t) in [("about", "About"), ("care", "Care"), ("post", "Delivery")] {
            let _ = write!(out, r#"<div class="{}" data-do="pick" data-k="tab" data-v="{k}">{t}</div>"#, on(k == tab, "on"));
        }
        let text = match tab.as_str() {
            "about" => x.about,
            "care" => x.care,
            "post" => "Two to three days. Free from $20.",
            _ => "undefined",
        };
        let _ = write!(out, "</div>\n<p>{text}</p></div></div>");
        (x.name.into(), out)
    }

    fn own_bag(&self) -> Page {
        let price = |l: &Line| item(f64::from(l.id)).map_or(0.0, |x| x.price);
        let sum = self.bag.iter().fold(0.0, |a, l| a + price(l) * l.n as f64);
        let off = VOUCHERS.iter().find(|(name, _)| *name == self.voucher).map_or(0.0, |(_, percent)| sum * percent / 100.0);
        let mut out = String::from("<h1>Your bag</h1>");
        for (k, l) in self.bag.iter().enumerate() {
            let Some(x) = item(f64::from(l.id)) else { continue };
            let _ = write!(
                out,
                "<div class=\"row\">{}<div class=\"grow\"><b>{}</b><br>{}, {}</div>\n<div class=\"step\"><div class=\"ib\" data-do=\"count\" data-k=\"{k}\" data-by=\"-1\">{}</div><span>{}</span><div class=\"ib\" data-do=\"count\" data-k=\"{k}\" data-by=\"1\">{}</div></div><span>{}</span><div class=\"ib gone\" data-do=\"drop\" data-k=\"{k}\">{}</div></div>",
                picture(x, &l.color),
                x.name,
                safe(&l.color),
                safe(&l.size),
                icon(MINUS),
                l.n,
                icon(PLUS),
                money(x.price * l.n as f64),
                icon(CROSS)
            );
        }
        if self.bag.is_empty() {
            out.push_str("<p>Nothing in here yet.</p>");
        }
        let _ = write!(
            out,
            "\n<div class=\"row\"><div class=\"grow\">Wrap it as a gift</div><div class=\"sw{}\" data-do=\"gift\"></div></div>\n<div class=\"row\"><div class=\"grow\"><input id=\"code\" placeholder=\"Code\" size=\"14\"> <button class=\"ib\" style=\"display:inline-grid;vertical-align:middle\" data-do=\"voucher\">{}</button></div></div>\n",
            on(self.gift, " on"),
            icon(GO)
        );
        if off != 0.0 {
            let _ = write!(out, r#"<div class="row"><div class="grow">Voucher {}</div>-{}</div>"#, self.voucher, money(off));
        }
        if self.gift {
            out.push_str(r#"<div class="row"><div class="grow">Gift wrap</div>$2.00</div>"#);
        }
        let all = money(sum - off + if self.gift { 2.0 } else { 0.0 });
        let _ = write!(out, "\n<div class=\"row\"><div class=\"grow\"><b>Together</b></div><b>{all}</b></div>");
        ("Your bag".into(), out)
    }

    fn later(&self) -> Page {
        let mut out = String::from("<h1>Saved for later</h1>");
        for x in self.saved.iter().filter_map(|id| item(f64::from(*id))) {
            let _ = write!(
                out,
                r#"<div class="row">{}<div class="grow"><a href="/item/{}">{}</a></div>{}<div class="ib on" data-do="save" data-id="{}">{}</div></div>"#,
                picture(x, x.colors[0]),
                x.id,
                x.name,
                money(x.price),
                x.id,
                icon(HEART)
            );
        }
        if self.saved.is_empty() {
            out.push_str("<p>Nothing saved yet.</p>");
        }
        ("Saved for later".into(), out)
    }

    fn repairs(&self, q: &Query) -> Page {
        let known = |month: &str| {
            let (y, m) = month.split_once('-')?;
            Some((y.parse().ok()?, m.parse().ok().filter(|m| (1..=12).contains(m))?))
        };
        let (y, m): (i64, i64) = known(q.get("month")).unwrap_or((2027, 1));
        let month = further(y, m, 0);
        let (first, next) = (first_day(y, m), first_day(y, m + 1));
        let (day, time, kind) = (q.get("day"), q.get("time"), q.get("kind"));
        let mut cells: Vec<String> = vec!["<td></td>".into(); (weekday(first) + 6).rem_euclid(7) as usize];
        for d in 1..=next - first {
            let iso = format!("{month}-{d:02}");
            let no = iso.as_str() < TODAY || TAKEN.contains(&iso.as_str()) || weekday(first + d - 1) == 0;
            let pick = if no { String::new() } else { format!(r#" data-do="pick" data-k="day" data-v="{iso}""#) };
            cells.push(format!(r#"<td class="day{}{}"{pick}>{d}</td>"#, on(no, " off"), on(iso == day, " sel")));
        }
        let weeks: String = cells.chunks(7).map(|w| format!("<tr>{}</tr>", w.concat())).collect();
        let arrow = |drawing, by| {
            button_icon(drawing, &format!(r#"style="cursor:pointer" data-do="pick" data-k="month" data-v="{}""#, further(y, m, by)))
        };
        let days: String = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"].iter().map(|d| format!("<th>{d}</th>")).collect();
        let kinds: String = REPAIRS.iter().map(|r| format!(r#"<div data-do="pick" data-k="kind" data-v="{r}">{r}</div>"#)).collect();
        let times: String = ["09:00", "10:30", "13:00", "15:30"]
            .iter()
            .map(|t| format!(r#"<span class="chip{}" data-do="pick" data-k="time" data-v="{t}">{t}</span>"#, on(*t == time, " on")))
            .collect();
        let mut out = format!(
            "<h1>We mend it for you</h1><div class=\"two\"><div><div class=\"bar\">{}<b>{}</b>{}</div>\n<table><tr>{days}</tr>{weeks}</table></div>\n<div><div class=\"drop\" style=\"margin:0 0 20px\" data-do=\"open\"><span>{}</span><div class=\"list\">{kinds}</div></div>\n<div class=\"bar\">{times}</div>\n<button class=\"go\" data-do=\"book\">Book it</button>",
            arrow(LEFT, -1),
            spoken(&month),
            arrow(RIGHT, 1),
            if kind.is_empty() { "What is broken?".into() } else { safe(kind) }
        );
        if !self.bookings.is_empty() {
            out.push_str("<h2>Your appointments</h2>");
            for b in &self.bookings {
                let _ =
                    write!(out, r#"<div class="row"><div class="grow">{}</div>{}, {}</div>"#, safe(&b.kind), spoken(&b.day), safe(&b.time));
            }
        }
        out.push_str("</div></div>");
        ("Repairs".into(), out)
    }

    fn choices(&self, q: &Query) -> Page {
        let mut out = String::from("<h1>Settings</h1>");
        for (k, t, d, yes) in [
            ("news", "News by mail", "Once a month, never more.", self.settings.news),
            ("sms", "Text me when my repair is ready", "Only about repairs.", self.settings.sms),
            ("dark", "Darker mat", "Easier on the eyes at night.", self.settings.dark),
        ] {
            let _ = write!(
                out,
                r#"<div class="row"><div class="grow"><b>{t}</b><br>{d}</div><div class="sw{}" data-do="set" data-k="{k}"></div></div>"#,
                on(yes, " on")
            );
        }
        out.push_str("\n<h2>Language</h2><div class=\"bar\">");
        for l in ["English", "Deutsch", "Français"] {
            let _ = write!(out, r#"<span class="chip{}" data-do="language" data-v="{l}">{l}</span>"#, on(l == self.language, " on"));
        }
        out.push_str("</div>\n<h2>Addresses</h2>");
        for a in &self.addresses {
            let (id, open) = (a.id, q.get("menu") == a.id.to_string());
            let first = on(id == self.main, r#" <span class="tag">first choice</span>"#);
            let next = if open { String::new() } else { id.to_string() };
            let menu = if open {
                format!(
                    r#"<div class="menu"><div data-do="main" data-id="{id}">Make it the first choice</div><div data-do="forget" data-id="{id}">Delete</div></div>"#
                )
            } else {
                String::new()
            };
            let _ = write!(
                out,
                r#"<div class="row"><div class="grow"><b>{}</b>{first}<br>{}</div><div class="ib" data-do="pick" data-k="menu" data-v="{next}">{}</div>{menu}</div>"#,
                a.name,
                a.street,
                icon(DOTS)
            );
        }
        ("Settings".into(), out)
    }

    // ------------------------------------------------------------- what buttons do

    /// `d` is what stands at the button, `q` what stands behind the address.
    fn press(&mut self, what: &str, d: &Value, q: &Query) {
        let word = |k: &str| match &d[k] {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        };
        let id = || to_number(&word("id"));
        let place = || word("k").parse().unwrap_or(usize::MAX);
        match what {
            "save" => {
                let n = id() as u32;
                if self.saved.contains(&n) { self.saved.retain(|x| *x != n) } else { self.saved.push(n) }
            }
            "add" => {
                let Some(x) = item(id()) else { return };
                let or = |k: &str, other: &str| Some(word(k)).filter(|v| !v.is_empty()).unwrap_or_else(|| other.to_string());
                let l = Line {
                    id: x.id,
                    color: or("color", x.colors[0]),
                    size: or("size", x.sizes[0]),
                    n: word("n").parse().ok().filter(|n| *n != 0).unwrap_or(1),
                };
                match self.bag.iter_mut().find(|b| b.id == l.id && b.color == l.color && b.size == l.size) {
                    Some(old) => old.n += l.n,
                    None => self.bag.push(l),
                }
            }
            "count" => {
                let k = place();
                let Some(l) = self.bag.get_mut(k) else { return };
                l.n += to_number(&word("by")) as i64;
                if l.n < 1 {
                    self.bag.remove(k);
                }
            }
            "drop" => {
                let k = place();
                if k < self.bag.len() {
                    self.bag.remove(k);
                }
            }
            "gift" => self.gift = !self.gift,
            "voucher" => {
                let code = js::trim(&word("code")).to_uppercase();
                self.voucher = if VOUCHERS.iter().any(|(name, _)| *name == code) { code } else { String::new() };
            }
            "filter" => self.filter = Some(word("color")).filter(|c| *c != self.filter).unwrap_or_default(),
            "sort" => self.sort = word("v"),
            "rate" => _ = self.stars.insert(id() as u32, to_number(&word("n")) as u32),
            "set" => {
                let s = &mut self.settings;
                match word("k").as_str() {
                    "news" => s.news = !s.news,
                    "sms" => s.sms = !s.sms,
                    "dark" => s.dark = !s.dark,
                    _ => {}
                }
            }
            "language" => self.language = word("v"),
            "main" => self.main = id() as u32,
            "forget" => self.addresses.retain(|a| f64::from(a.id) != id()),
            "book" => {
                let [day, time, kind] = ["day", "time", "kind"].map(|k| q.get(k).to_string());
                if ![&day, &time, &kind].iter().any(|x| x.is_empty()) {
                    self.bookings.push(Booking { day, time, kind });
                }
            }
            _ => {}
        }
    }

    fn whole(&self, (title, main): &Page) -> String {
        format!(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{title} | Loose Ends</title><style>\n{STYLE}</style></head><body>\n<header><a class=\"name\" href=\"/\">Loose Ends</a><a href=\"/\">Shop</a><a href=\"/repairs\">Repairs</a><a href=\"/saved\">{}</a><a href=\"/settings\">{}</a><a href=\"/bag\">{}<b>{}</b></a></header><main>{main}</main><script>({})()</script></body></html>",
            icon(HEART),
            icon(GEAR),
            icon(BAG),
            self.count(),
            CLIENT.trim_end()
        )
    }
}

const HTML: &str = "text/html; charset=utf-8";
const LOST: &str = r#"<!doctype html><title>Not found</title><h1>There is no such page.</h1><a href="/">Back to the shop</a>"#;

async fn reply(state: Arc<Mutex<State>>, req: Request<Incoming>) -> Response<Body> {
    let (path, query) = (req.uri().path().to_string(), Query::new(req.uri().query().unwrap_or_default()));
    let what = path.strip_prefix("/do/").filter(|_| req.method() == Method::POST).map(str::to_string);
    let body = if what.is_some() { read(req.into_body()).await.unwrap_or_default() } else { Default::default() };
    let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(what) = what {
        let q = Query::new(query.get("q"));
        state.press(&what, &serde_json::from_slice(&body).unwrap_or_default(), &q);
        let at = if query.get("at").is_empty() { "/" } else { query.get("at") };
        let main = state.page(at, &q).map_or(String::new(), |(_, main)| main);
        return answer(200, "application/json", json!({ "main": main, "count": state.count() }).to_string());
    }
    if path == "/state.json" {
        return answer(200, "application/json", serde_json::to_string(&*state).unwrap_or_default());
    }
    match state.page(&path, &query) {
        Some(page) => answer(200, HTML, state.whole(&page)),
        None => answer(404, HTML, LOST),
    }
}

/// A shop that nobody has been to yet.
pub fn shop() -> Handler {
    let state = Arc::new(Mutex::new(State::default()));
    Arc::new(move |req| Box::pin(reply(state.clone(), req)))
}

/// Opens it until the program is ended.
pub async fn serve(port: u16) -> Result<()> {
    // With these words Unsnag knows that a copy only needs another port, and starts it once more.
    let server = Server::on(port, shop()).await.map_err(|e| Error::new(e.to_string().replace("is taken", "is already in use")))?;
    let _ = writeln!(std::io::stdout(), "Loose Ends is open: {}", server.url);
    std::future::pending().await
}
