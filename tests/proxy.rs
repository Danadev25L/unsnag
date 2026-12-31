//! The server that puts the fixes into every page on the way.

mod site;

use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use brotli::CompressorWriter;
use flate2::Compression;
use flate2::write::{GzEncoder, ZlibEncoder};
use hyper::HeaderMap;
use pacenote::engine::{Open, Say};
use reqwest::Method;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use site::{Look, Pages, Said, Site, browser, fixes, page, page_with, run, wait};
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use unsnag::patch::build;
use unsnag::proxy::{allow, always, fresh, place, serve};
use unsnag::web::Server;

const VISIT: [(&str, &str); 2] = [("accept", "text/html,application/xhtml+xml"), ("sec-fetch-dest", "document")];

fn script() -> String {
    build(&fixes(json!([{ "find": ".x", "set": { "aria-label": "Schließen ✓" } }])), "")
}

fn html() -> String {
    page_with(r#"<button class="x"><svg></svg></button>"#, Look { title: "Grüße", ..Default::default() })
}

fn silent() -> Say {
    Arc::new(|_: &str| {})
}

struct Answer {
    status: u16,
    headers: HeaderMap,
    body: Vec<u8>,
}

impl Answer {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    fn header(&self, name: &str) -> &str {
        self.headers.get(name).map(|v| v.to_str().unwrap()).unwrap_or_default()
    }
}

/// A question to the server, answered with everything there is.
async fn ask(url: &str, headers: &[(&str, &str)]) -> Answer {
    send(Method::GET, url, headers, "").await
}

async fn send(method: Method, url: &str, headers: &[(&str, &str)], body: &'static str) -> Answer {
    let web = reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).build().unwrap();
    let mut q = web.request(method, url);
    for (name, value) in headers {
        q = q.header(*name, *value);
    }
    let q = if body.is_empty() { q } else { q.body(body) };
    let r = q.send().await.unwrap();
    Answer { status: r.status().as_u16(), headers: r.headers().clone(), body: r.bytes().await.unwrap().to_vec() }
}

/// The website, and what stands in front of it
struct Pair {
    url: String,
    front: Server,
    site: Site,
}

async fn pair(pages: Pages) -> Pair {
    let site = pages.start().await;
    let front = serve(&site.url, always(script()), 0, silent()).await.unwrap();
    Pair { url: front.url.clone(), front, site }
}

/// The name of the button and the title, as a browser sees them
async fn seen(url: &str) -> Value {
    let p = browser().await.new_page(Open::default()).await.unwrap();
    p.goto(url).await.unwrap();
    let seen = p.eval("[document.querySelector('.x').getAttribute('aria-label'), document.title]").await.unwrap();
    p.close().await;
    seen
}

#[test]
fn every_page_has_the_script_as_the_first_thing_in_its_head_and_the_names_are_there() {
    run(async {
        let html = html();
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(html.as_bytes()).unwrap();
        let mut zlib = ZlibEncoder::new(Vec::new(), Compression::default());
        zlib.write_all(html.as_bytes()).unwrap();
        let mut br = Vec::new();
        CompressorWriter::new(&mut br, 4096, 5, 20).write_all(html.as_bytes()).unwrap();
        let packed = |data: Vec<u8>, how: &str| Said::data(data, "text/html; charset=utf-8").header("content-encoding", how);
        let gz = gz.finish().unwrap();
        let pages = site::site()
            .page("/", html.as_str())
            .page("/gz", packed(gz.clone(), "gzip"))
            .page("/zlib", packed(zlib.finish().unwrap(), "deflate"))
            .page("/br", packed(br, "BR"))
            .page("/empty", packed(Vec::new(), "gzip"))
            .page("/cut", packed(gz[..40].to_vec(), "gzip"));
        let s = pair(pages).await;
        for path in ["/", "/gz", "/zlib", "/br", "/nothing"] {
            let r = ask(&format!("{}{path}", s.url), &VISIT).await;
            assert_eq!(r.status, if path == "/nothing" { 404 } else { 200 });
            let text = r.text();
            assert!(text.contains("<head><script>/*! Made with Unsnag"), "{path}: {text}");
            assert!(text.ends_with("</body></html>"), "{path}: {text}");
            assert_eq!(r.header("content-encoding"), "");
        }
        assert!(ask(&format!("{}/empty", s.url), &VISIT).await.text().starts_with("<script>/*! Made with Unsnag"));
        assert_eq!(ask(&format!("{}/cut", s.url), &VISIT).await.status, 502);
        assert_eq!(seen(&format!("{}/gz", s.url)).await, json!(["Schließen ✓", "Grüße"]));
    })
}

#[test]
fn what_is_not_a_page_comes_through_byte_by_byte() {
    run(async {
        let bytes: Vec<u8> = (0..200_000_u32).map(|i| (i * 7 % 256) as u8).collect();
        let s = pair(
            site::site()
                .page("/p.png", Said::data(bytes.clone(), "image/png"))
                .page("/api", Said::from(r#"{"html":"<head>"}"#).kind("application/json"))
                .page("/piece", "<tr><td>a piece</td></tr>")
                .page("/old", Said::from(html()).status(304))
                .page("/", html()),
        )
        .await;
        let at = |path: &str| format!("{}{path}", s.url);
        assert!(ask(&at("/p.png"), &[]).await.body == bytes);
        assert_eq!(ask(&at("/api"), &[]).await.text(), r#"{"html":"<head>"}"#);
        // A script that asks for a piece of HTML gets just that.
        let piece = "<tr><td>a piece</td></tr>";
        assert_eq!(ask(&at("/piece"), &[("accept", "text/html"), ("sec-fetch-dest", "empty")]).await.text(), piece);
        assert_eq!(ask(&at("/piece"), &[("accept", "*/*")]).await.text(), piece);
        assert_eq!(ask(&at("/piece"), &[("accept", "text/html"), ("x-requested-with", "XMLHttpRequest")]).await.text(), piece);
        let whole = ask(&at("/"), &[("accept", "text/html"), ("sec-fetch-dest", "empty")]).await.text();
        assert!(whole.contains("Made with Unsnag"));
        // Answers without a body stay without one.
        let head = send(Method::HEAD, &at("/"), &VISIT, "").await;
        assert_eq!((head.status, head.header("content-length"), head.body.len()), (200, html().len().to_string().as_str(), 0));
        let old = ask(&at("/old"), &VISIT).await;
        assert_eq!((old.status, old.body.len()), (304, 0));
    })
}

#[test]
fn forms_redirects_and_logins_work_as_before() {
    run(async {
        let got = Arc::new(Mutex::new(None));
        let heard = got.clone();
        let buy = move |q: &site::Asked| {
            *heard.lock().unwrap() = Some(q.clone());
            let cookies =
                ["a=1; Domain=shop.example; Path=/; Secure; HttpOnly", "__Host-b=2; Path=/; Secure", "c=3; SameSite=None; Secure"];
            let to = format!("http://{}/thanks", q.header("host"));
            cookies.iter().fold(Said::from("").status(303).header("location", &to), |said, c| said.header("set-cookie", c))
        };
        let s = pair(site::site().on("POST /buy", buy).on("/thanks", |q| page(&format!("<p>{}</p>", q.header("cookie"))).into())).await;
        let referer = format!("{}/cart?x=1", s.url);
        let headers = [("origin", s.url.as_str()), ("referer", &referer), ("content-type", "application/x-www-form-urlencoded")];
        let r = send(Method::POST, &format!("{}/buy", s.url), &headers, "n=2").await;
        let got = got.lock().unwrap().clone().unwrap();
        assert_eq!(got.body, "n=2");
        assert_eq!(got.header("origin"), s.site.url);
        assert_eq!(got.header("referer"), format!("{}/cart?x=1", s.site.url));
        assert_eq!(format!("http://{}", got.header("host")), s.site.url);
        assert_eq!(got.header("content-length"), "3");
        assert_eq!(r.header("location"), format!("{}/thanks", s.url));
        let cookies: Vec<_> = r.headers.get_all("set-cookie").iter().map(|v| v.to_str().unwrap()).collect();
        assert_eq!(cookies, ["a=1; Path=/; HttpOnly", "__Host-b=2; Path=/; Secure", "c=3; SameSite=Lax"]);
    })
}

/// Found by comparing both versions with thousands of random questions.
#[test]
fn questions_without_a_body_and_addresses_with_odd_letters() {
    run(async {
        let length = |q: &site::Asked| q.header("content-length").into();
        // Nobody should write an address like this, but some do. The browser must not leave us because of it.
        let away = |q: &site::Asked| Said::from("").status(302).header("location", &format!("http://{}/caf\u{e9} 1", q.header("host")));
        let s = pair(site::site().on("POST /empty", length).on("/away", away)).await;
        // Some servers refuse a question that could have a body and does not say how long it is.
        assert_eq!(send(Method::POST, &format!("{}/empty", s.url), &[], "").await.text(), "0");
        assert_eq!(ask(&format!("{}/away", s.url), &VISIT).await.header("location"), format!("{}/caf%E9%201", s.url));
    })
}

#[test]
fn a_page_with_a_charset_of_its_own_keeps_it() {
    run(async {
        let old = r#"<!doctype html><html><head><meta charset="iso-8859-1"><title>x</title></head><body><button class="x"></button><p id="t">Grüße</p></body></html>"#;
        let latin = |text: &str| text.chars().map(|c| c as u8).collect::<Vec<_>>();
        let s = pair(site::site().page("/", Said::data(latin(old), "text/html"))).await;
        let r = ask(&s.url, &VISIT).await;
        assert_eq!(r.header("content-type"), "text/html; charset=iso-8859-1");
        assert!(r.body.windows(5).any(|w| w == latin("Grüße")));
        assert_eq!(seen(&s.url).await, json!(["Schließen ✓", "x"]));
    })
}

#[test]
fn a_security_policy_lets_our_script_in_and_nothing_else() {
    run(async {
        let hash = |text: &str| BASE64_STANDARD.encode(Sha256::digest(text));
        let ours = hash(script().trim());
        let h = format!("'sha256-{ours}'");
        let cases = [
            ("default-src 'self'", format!("default-src 'self'; script-src 'self' {h}")),
            ("script-src 'none'; img-src *", format!("script-src {h}; img-src *")),
            ("script-src 'nonce-a' 'unsafe-inline'", format!("script-src 'nonce-a' 'unsafe-inline' {h}")),
            ("script-src 'self' 'unsafe-inline'", "script-src 'self' 'unsafe-inline'".into()),
            ("img-src *", "img-src *".into()),
            (
                "script-src 'self'; script-src-elem https://a.example, default-src 'none'",
                format!("script-src 'self'; script-src-elem https://a.example {h}, default-src 'none'; script-src {h}"),
            ),
        ];
        for (policy, expected) in cases {
            assert_eq!(allow(policy, &ours), expected);
        }
        let policy = "default-src 'self'; script-src 'self' 'nonce-abc'";
        let s = pair(site::site().page("/", Said::from(html()).header("content-security-policy", policy))).await;
        let r = ask(&s.url, &VISIT).await;
        assert_eq!(r.header("content-security-policy"), format!("{policy} {h}"));
        // The hash fits what really stands in the page.
        let text = r.text();
        let inside = text.split_once("<script>").and_then(|(_, rest)| rest.split_once("</script>")).unwrap().0;
        assert_eq!(hash(inside), ours);
        assert_eq!(seen(&s.url).await[0], "Schließen ✓");
    })
}

#[test]
fn the_script_finds_its_place_in_odd_pages() {
    let at = |html: &str| {
        let (before, after) = html.split_at(place(html.as_bytes()).unwrap_or_default());
        format!("{before}|{after}")
    };
    let cases = [
        (
            r#"<!-- <head> --><!DOCTYPE html><HTML lang=en><Head class="a"><title>"#,
            r#"<!-- <head> --><!DOCTYPE html><HTML lang=en><Head class="a">|<title>"#,
        ),
        ("<!doctype html><title>x</title><p>", "<!doctype html>|<title>x</title><p>"),
        ("<html><body><header>", "<html>|<body><header>"),
        ("<header>hi</header>", "|<header>hi</header>"),
        ("<title>x</title>", "|<title>x</title>"),
    ];
    for (html, expected) in cases {
        assert_eq!(at(html), expected);
    }
}

/// A server that echoes on /live, and takes its time for everything else
async fn slow() -> String {
    let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", door.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut line, _)) = door.accept().await {
            tokio::spawn(async move {
                let heard = until_blank(&mut line).await;
                let origin = heard.lines().find_map(|l| l.strip_prefix("origin: ")).unwrap_or_default().to_string();
                if heard.to_lowercase().contains("upgrade: echo") {
                    let hello = format!("HTTP/1.1 101 Switching\r\nupgrade: echo\r\nconnection: Upgrade\r\nx-origin: {origin}\r\n\r\n");
                    line.write_all(hello.as_bytes()).await.unwrap();
                    let (mut from, mut to) = line.split();
                    let _ = tokio::io::copy(&mut from, &mut to).await;
                    return;
                }
                let first = format!("<!doctype html><html><head></head><body><p>first</p>{}", " ".repeat(2000));
                let last = "<p>last</p></body></html>";
                let head = "HTTP/1.1 200 OK\r\ncontent-type: text/html\r\ntransfer-encoding: chunked\r\n\r\n";
                line.write_all(format!("{head}{:x}\r\n{first}\r\n", first.len()).as_bytes()).await.unwrap();
                wait(400).await;
                let _ = line.write_all(format!("{:x}\r\n{last}\r\n0\r\n\r\n", last.len()).as_bytes()).await;
            });
        }
    });
    url
}

/// Reads the head of a question or an answer
async fn until_blank(line: &mut TcpStream) -> String {
    let mut heard = Vec::new();
    while !heard.ends_with(b"\r\n\r\n") {
        heard.push(line.read_u8().await.unwrap());
    }
    String::from_utf8(heard).unwrap()
}

#[test]
fn live_connections_and_slow_pages_go_through() {
    run(async {
        let to = slow().await;
        let front = serve(&to, always(script()), 0, silent()).await.unwrap();
        // The first part is there long before the last one.
        let web = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut r = web.get(&front.url).header("accept", "text/html").send().await.unwrap();
        let (begun, mut first, mut text) = (Instant::now(), None, String::new());
        while let Some(piece) = r.chunk().await.unwrap() {
            text += &String::from_utf8_lossy(&piece);
            if text.contains("<p>first") && first.is_none() {
                first = Some(begun.elapsed());
            }
        }
        let (first, all) = (first.unwrap().as_millis(), begun.elapsed().as_millis());
        assert!(first < 200 && all >= 300, "{first} {all}");
        let at = |word: &str| text.find(word).unwrap();
        assert!(at("Made with Unsnag") < at("<p>first") && at("<p>first") < at("<p>last"));

        let host = front.url.strip_prefix("http://").unwrap();
        let open = async || {
            let mut line = TcpStream::connect(host).await.unwrap();
            let q = format!("GET /live HTTP/1.1\r\nhost: {host}\r\norigin: {}\r\nconnection: Upgrade\r\nupgrade: echo\r\n\r\n", front.url);
            line.write_all(q.as_bytes()).await.unwrap();
            let head = until_blank(&mut line).await;
            assert!(head.starts_with("HTTP/1.1 101 "), "{head}");
            assert!(head.contains(&format!("x-origin: {to}\r\n")), "{head}");
            line.write_all(b"hello").await.unwrap();
            let mut heard = [0; 5];
            line.read_exact(&mut heard).await.unwrap();
            assert_eq!(&heard, b"hello");
            line
        };
        let mut line = open().await;
        line.shutdown().await.unwrap();
        assert_eq!(line.read(&mut [0; 8]).await.unwrap(), 0);
        // The end of the server ends them all.
        let mut line = open().await;
        front.close();
        let ended = tokio::time::timeout(Duration::from_secs(2), line.read(&mut [0; 8])).await;
        assert!(matches!(ended, Ok(Ok(0) | Err(_))), "{ended:?}");
    })
}

#[test]
fn it_is_only_for_this_computer_and_it_says_so_when_the_site_is_not_there() {
    run(async {
        let s = pair(site::site().page("/", html())).await;
        let evil = ask(&s.url, &[("host", "evil.example")]).await;
        assert_eq!((evil.status, evil.text().as_str()), (403, "This server is only for the computer it runs on.\n"));
        assert_eq!(ask(&s.url, &[("host", "localhost:1234")]).await.status, 200);
        s.front.close();
        s.site.close();
        wait(30).await;
        let said = Arc::new(Mutex::new(Vec::new()));
        let heard = said.clone();
        let say: Say = Arc::new(move |text: &str| heard.lock().unwrap().push(text.to_string()));
        let gone = serve(&s.site.url, always(script()), 0, say).await.unwrap();
        let r = ask(&format!("{}/a?b=1", gone.url), &[]).await;
        let refused = format!("connect ECONNREFUSED {}", s.site.url.strip_prefix("http://").unwrap());
        assert_eq!((r.status, r.text()), (502, format!("{} does not answer: {refused}\n", s.site.url)));
        assert_eq!(*said.lock().unwrap(), [format!("GET /a?b=1: {refused}")]);
    })
}

#[test]
fn a_changed_patch_counts_at_once_a_broken_one_does_not() {
    run(async {
        let file = std::env::temp_dir().join(format!("unsnag-fresh-{}.json", std::process::id()));
        let said = Arc::new(Mutex::new(Vec::new()));
        let heard = said.clone();
        let next = fresh(file.clone(), Arc::new(move |text: &str| heard.lock().unwrap().push(text.to_string())));
        let last = || said.lock().unwrap().pop().unwrap();
        let mut time = 1_000_000_000;
        let mut save = |text: String| {
            std::fs::write(&file, text).unwrap();
            time += 10;
            let at = SystemTime::UNIX_EPOCH + Duration::from_secs(time);
            std::fs::File::options().write(true).open(&file).unwrap().set_modified(at).unwrap();
        };
        let patch = |find: &str, set: Value| json!({ "unsnag": 1, "fixes": [{ "find": find, "set": set }] }).to_string();
        assert_eq!(next().await, "");
        assert_eq!(last(), format!("There is no {}, so the site is shown as it is.", file.display()));
        next().await;
        assert!(said.lock().unwrap().is_empty());
        save(patch(".x", json!({ "aria-label": "Schließen ✓" })));
        assert!(next().await.contains("Schlie"));
        save("{".into());
        assert!(next().await.contains("Schlie"));
        next().await;
        assert_eq!(said.lock().unwrap().len(), 1);
        save(patch(".y", json!({ "aria-label": "Buy" })));
        assert!(next().await.contains("Buy"));
        save(patch(".y", json!({ "onclick": "steal()" })));
        assert!(next().await.contains("Buy"));
        assert!(last().contains("may not be set"));
        std::fs::remove_file(&file).unwrap();
    })
}
