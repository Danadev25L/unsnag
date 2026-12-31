//! A folder with finished files as a website, answered the way static hosts do it.

use crate::path;
use crate::web::{Body, Server, answer, full};
use hyper::Response;
use hyper::header::{CACHE_CONTROL, HeaderValue, LOCATION};
use pacenote::{Error, Result, js};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use url::Url;

const TYPES: [(&str, &str); 26] = [
    (".html", "text/html; charset=utf-8"),
    (".htm", "text/html; charset=utf-8"),
    (".css", "text/css; charset=utf-8"),
    (".js", "text/javascript; charset=utf-8"),
    (".mjs", "text/javascript; charset=utf-8"),
    (".json", "application/json"),
    (".webmanifest", "application/manifest+json"),
    (".xml", "application/xml"),
    (".txt", "text/plain; charset=utf-8"),
    (".md", "text/plain; charset=utf-8"),
    (".svg", "image/svg+xml"),
    (".png", "image/png"),
    (".jpg", "image/jpeg"),
    (".jpeg", "image/jpeg"),
    (".gif", "image/gif"),
    (".webp", "image/webp"),
    (".avif", "image/avif"),
    (".ico", "image/x-icon"),
    (".woff", "font/woff"),
    (".woff2", "font/woff2"),
    (".ttf", "font/ttf"),
    (".wasm", "application/wasm"),
    (".pdf", "application/pdf"),
    (".mp4", "video/mp4"),
    (".webm", "video/webm"),
    (".mp3", "audio/mpeg"),
];

/// The type of a file by its ending, such as ".html". Nothing if it is not known.
pub fn kind(ending: &str) -> Option<&'static str> {
    TYPES.iter().find(|(name, _)| name.eq_ignore_ascii_case(ending)).map(|(_, kind)| *kind)
}

async fn file(path: PathBuf) -> Option<PathBuf> {
    tokio::fs::metadata(&path).await.is_ok_and(|m| m.is_file()).then_some(path)
}

/// The file for an address, and the status of the answer.
///
/// /about is about.html or about/index.html. An address without a file is the page 404.html, or, in an
/// app that makes its addresses by itself, the start page.
pub async fn find(folder: &Path, path: &str) -> (Option<PathBuf>, u16) {
    let root = path::resolve("", folder);
    let Some(path) = js::decode_part(path) else { return (None, 400) };
    let at = path::join(&root, &path);
    // Nothing outside of the folder, and nothing hidden
    let hidden = |part: &str| part.len() > 1 && part.starts_with('.') && part != ".well-known";
    if path::relative(&root, &at).to_string_lossy().split(['/', '\\']).any(hidden) {
        return (None, 404);
    }
    if !path.ends_with('/')
        && let Some(hit) = file(at.clone()).await
    {
        return (Some(hit), 200);
    }
    if at != root {
        let mut page = at.clone().into_os_string();
        page.push(".html");
        if let Some(hit) = file(page.into()).await {
            return (Some(hit), 200);
        }
    }
    if let Some(hit) = file(at.join("index.html")).await {
        return (Some(hit), 200);
    }
    if !path::ending(&at).is_empty() {
        return (None, 404);
    }
    match file(root.join("404.html")).await {
        Some(lost) => (Some(lost), 404),
        None => (file(root.join("index.html")).await, 200),
    }
}

pub async fn host(folder: &Path) -> Result<Server> {
    if !tokio::fs::metadata(folder).await.is_ok_and(|m| m.is_dir()) {
        return Err(Error::new(format!("There is no folder {}.", folder.display())));
    }
    let folder = path::resolve("", folder);
    Server::start(Arc::new(move |q| {
        let folder = folder.clone();
        Box::pin(async move { send(&folder, &q.uri().to_string()).await })
    }))
    .await
}

async fn send(folder: &Path, asked: &str) -> Response<Body> {
    let base = Url::parse("http://x").expect("an address");
    let Ok(url) = base.join(asked) else { return answer(400, "text/plain", "Not found\n") };
    let (found, status) = find(folder, url.path()).await;
    let Some(found) = found else { return answer(if status == 200 { 404 } else { status }, "text/plain", "Not found\n") };
    // Without the slash at the end, addresses inside of the page would point to the wrong place.
    let whole = [".html", ".htm", "/"].iter().any(|end| url.path().ends_with(end));
    if status == 200 && !whole && found.ends_with("index.html") {
        let own = path::join(folder, js::decode_part(url.path()).unwrap_or_default()).join("index.html");
        let query = url.query().filter(|q| !q.is_empty()).map(|q| format!("?{q}")).unwrap_or_default();
        if own == found
            && let Ok(to) = HeaderValue::try_from(format!("{}/{query}", url.path()))
        {
            let mut a = Response::new(full(""));
            *a.status_mut() = hyper::StatusCode::MOVED_PERMANENTLY;
            a.headers_mut().insert(LOCATION, to);
            return a;
        }
    }
    let Ok(data) = tokio::fs::read(&found).await else { return answer(500, "text/plain", "") };
    let mut a = answer(status, kind(&path::ending(&found)).unwrap_or("application/octet-stream"), data);
    a.headers_mut().insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::Method;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[tokio::test]
    async fn a_folder_is_answered_like_static_hosts_do_it() {
        let dir = std::env::temp_dir().join(format!("unsnag-static-{}", std::process::id()));
        let at = dir.join("host");
        let files = [
            ("index.html", "front"),
            ("about.html", "about"),
            ("shop/index.html", "shop"),
            ("shop/a b.html", "with a space"),
            ("app.js", "x"),
            (".env", "secret"),
            (".git/config", "secret"),
            (".well-known/x.txt", "known"),
            ("data.json", "{}"),
            ("../outside.html", "outside"),
            ("../host.html", "a neighbour with the name of the folder"),
        ];
        std::fs::create_dir_all(&at).unwrap();
        for (path, text) in files {
            std::fs::create_dir_all(at.join(path).parent().unwrap()).unwrap();
            std::fs::write(at.join(path), text).unwrap();
        }
        let path = async |p: &str| {
            let (found, status) = find(&at, p).await;
            format!("{status} {}", found.map(|f| f.strip_prefix(&at).unwrap().display().to_string()).unwrap_or_default())
        };
        let cases = [
            ("/", "200 index.html"),
            ("/about", "200 about.html"),
            ("/about.html", "200 about.html"),
            ("/shop/", "200 shop/index.html"),
            ("/shop", "200 shop/index.html"),
            ("/shop/a%20b", "200 shop/a b.html"),
            ("/app.js", "200 app.js"),
            ("/.well-known/x.txt", "200 .well-known/x.txt"),
            // Nothing outside of the folder, nothing hidden, and a missing picture is no page.
            ("/../outside.html", "404 "),
            ("/%2e%2e/outside.html", "404 "),
            ("/..%2foutside.html", "404 "),
            ("/.env", "404 "),
            ("/.git/config", "404 "),
            ("/no.png", "404 "),
            ("/about.html/", "404 "),
            ("/%zz", "400 "),
            // An app that makes its addresses by itself gets its start page, unless there is a page for lost visitors.
            ("/some/view", "200 index.html"),
        ];
        for (asked, expected) in cases {
            assert_eq!(path(asked).await, expected, "{asked}");
        }
        std::fs::write(at.join("404.html"), "lost").unwrap();
        assert_eq!(path("/some/view").await, "404 404.html");

        let s = host(&at).await.unwrap();
        let web = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).no_proxy().build().unwrap();
        let get = async |method: Method, p: &str| {
            let r = web.request(method, format!("{}{p}", s.url)).send().await.unwrap();
            let word = |name: &str| r.headers().get(name).map(|v| v.to_str().unwrap().to_string());
            let (status, kind, long) =
                (r.status().as_u16(), word("content-type").or(word("location")).unwrap(), word("content-length").unwrap());
            (status, kind, r.text().await.unwrap(), long)
        };
        let html = "text/html; charset=utf-8".to_string();
        assert_eq!(get(Method::GET, "/about").await, (200, html.clone(), "about".into(), "5".into()));
        assert_eq!(get(Method::GET, "/shop?x=1").await, (301, "/shop/?x=1".into(), String::new(), "0".into()));
        assert_eq!(get(Method::GET, "/data.json").await, (200, "application/json".into(), "{}".into(), "2".into()));
        assert_eq!(get(Method::HEAD, "/about").await, (200, html, String::new(), "5".into()));
        // The others clean such an address before it is sent.
        let mut line = tokio::net::TcpStream::connect(("127.0.0.1", s.port)).await.unwrap();
        line.write_all(b"GET /../outside.html HTTP/1.1\r\nhost: x\r\nconnection: close\r\n\r\n").await.unwrap();
        let mut said = String::new();
        line.read_to_string(&mut said).await.unwrap();
        assert!(said.starts_with("HTTP/1.1 404 "), "{said}");
        let nowhere = host(&dir.join("nowhere")).await.err().unwrap().to_string();
        assert!(nowhere.starts_with("There is no folder /"), "{nowhere}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
