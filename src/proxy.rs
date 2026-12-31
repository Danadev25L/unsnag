//! The website with the fixes in it, without touching a single file: a small server that stands
//! in front of it and puts unsnag.js into every page. For looking at the result, for trying it
//! with any AI agent, and for websites whose source is somewhere else.

use crate::config::after_host;
use crate::json;
use crate::patch::{build, checked};
use crate::web::{self, Body, Client, Server, answer, full};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use brotli::DecompressorWriter;
use flate2::write::{MultiGzDecoder, ZlibDecoder};
use futures_util::future::BoxFuture;
use futures_util::stream;
use http_body_util::{BodyExt, StreamBody};
use hyper::body::{Body as _, Bytes, Frame, Incoming};
use hyper::header::{self, HeaderMap, HeaderName, HeaderValue};
use hyper::{Method, Request, Response, StatusCode, upgrade};
use hyper_util::rt::TokioIo;
use pacenote::engine::Say;
use pacenote::{Error, Result, js};
use regex::{Regex, bytes};
use sha2::{Digest, Sha256};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};
use std::time::SystemTime;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use url::{Position, Url};

/// So much of a page is read before it is sent on. Browsers look for the charset in the first 1,024 bytes.
const LITTLE: usize = 1024;
const MUCH: usize = 65536;
const POLICIES: [HeaderName; 2] = [header::CONTENT_SECURITY_POLICY, header::CONTENT_SECURITY_POLICY_REPORT_ONLY];

static HERE: LazyLock<Regex> = LazyLock::new(|| js::re(r"^(localhost|127\.0\.0\.1|\[::1\]|[\w.-]+\.localhost)(:\d+)?$", "i"));
static PAGE: LazyLock<Regex> = LazyLock::new(|| js::re(r"^(text\/html|application\/xhtml\+xml)", "i"));

/// A pattern for bytes, whatever their charset is
fn raw(pattern: &str) -> bytes::Regex {
    bytes::Regex::new(&format!("(?i-u){pattern}")).expect("a pattern")
}

/// Gives the script for the next page, made with `build`. An empty text means: none.
pub type Script = Arc<dyn Fn() -> BoxFuture<'static, String> + Send + Sync>;

/// Always the same script
pub fn always(script: String) -> Script {
    Arc::new(move || {
        let s = script.clone();
        Box::pin(async move { s })
    })
}

/// The fixes in a file, always in their newest form. A broken file is reported once, and the last good one stays.
pub fn fresh(file: PathBuf, say: Say) -> Script {
    let last = Arc::new(Mutex::new((None, String::new())));
    Arc::new(move || {
        let (last, file, say) = (last.clone(), file.clone(), say.clone());
        Box::pin(async move {
            let (time, script) = &mut *last.lock().await;
            let now: Option<SystemTime> = tokio::fs::metadata(&file).await.and_then(|m| m.modified()).ok();
            if time.replace(now) == Some(now) {
                return script.clone();
            }
            if now.is_none() {
                say(&format!("There is no {}, so the site is shown as it is.", file.display()));
                script.clear();
                return String::new();
            }
            match written(&file).await {
                Ok(new) => *script = new,
                Err(e) => say(&format!("{}: {e}", file.display())),
            }
            script.clone()
        })
    })
}

async fn written(file: &Path) -> Result<String> {
    let text = tokio::fs::read(file).await?;
    let patch = checked(&json::parse(&String::from_utf8_lossy(&text))?)?;
    Ok(build(&patch.fixes, &patch.made))
}

/// Where the script belongs: at the very beginning of the head, before anything else can run. Nothing if it is not there (yet).
pub fn place(html: &[u8]) -> Option<usize> {
    static TAGS: LazyLock<bytes::Regex> = LazyLock::new(|| {
        raw(
            r"<!--(?s:.)*?(?:-->|\z)|<!doctype[^>]*>|<html(?:[\s\xa0][^>]*)?>|<head(?:[\s\xa0][^>]*)?>|<(?:body|script|title|meta|link|style)\b",
        )
    });
    let mut at = None;
    for tag in TAGS.find_iter(html).filter(|tag| !tag.as_bytes().starts_with(b"<!--")) {
        if !tag.as_bytes().ends_with(b">") {
            return at.or(Some(0));
        }
        at = Some(tag.end());
        if tag.as_bytes()[..5].eq_ignore_ascii_case(b"<head") {
            break;
        }
    }
    at
}

/// A content security policy that lets our script in as well, and nothing else.
pub fn allow(policy: &str, hash: &str) -> String {
    // Several policies in one header are separated by commas. All of them count.
    policy.split(',').map(|one| allow_in(one, hash).unwrap_or_else(|| one.to_string())).collect::<Vec<_>>().join(", ")
}

/// Nothing if the script is allowed already.
fn allow_in(policy: &str, hash: &str) -> Option<String> {
    let mut rules: Vec<Vec<&str>> = policy.split(';').map(|rule| rule.split(js::is_space).filter(|w| !w.is_empty()).collect()).collect();
    rules.retain(|rule| !rule.is_empty());
    let find = |name: &str| rules.iter().position(|rule| rule[0].eq_ignore_ascii_case(name));
    let at = find("script-src-elem").or_else(|| find("script-src")).or_else(|| find("default-src"))?;
    let list = &rules[at][1..];
    // Everything inline is allowed. A hash would switch that off.
    let strict = |word: &&str| {
        let word = word.to_ascii_lowercase();
        let sha = word.strip_prefix("'sha").and_then(|rest| rest.split_once('-')).map(|(size, _)| size);
        word.starts_with("'nonce-")
            || word.starts_with("'strict-dynamic")
            || sha.is_some_and(|size| !size.is_empty() && size.bytes().all(|b| b.is_ascii_digit()))
    };
    if list.iter().any(|word| word.eq_ignore_ascii_case("'unsafe-inline'")) && !list.iter().any(strict) {
        return None;
    }
    let ours = format!("'sha256-{hash}'");
    let more = list.iter().copied().filter(|word| !word.eq_ignore_ascii_case("'none'")).chain([ours.as_str()]);
    if rules[at][0].eq_ignore_ascii_case("default-src") {
        let rule = ["script-src"].into_iter().chain(more).collect();
        rules.push(rule);
    } else {
        rules[at] = [rules[at][0]].into_iter().chain(more).collect();
    }
    Some(rules.iter().map(|rule| rule.join(" ")).collect::<Vec<_>>().join("; "))
}

/// Everything that stands under this name in the headers, as Node puts it together. Every byte is one character.
fn said(headers: &HeaderMap, name: &HeaderName) -> String {
    let all: Vec<String> = headers.get_all(name).iter().map(|v| v.as_bytes().iter().copied().map(char::from).collect()).collect();
    all.join(", ")
}

fn value(text: &str) -> HeaderValue {
    let bytes: Vec<u8> = text.chars().map(|c| u8::try_from(c).unwrap_or(b'?')).collect();
    HeaderValue::from_bytes(&bytes).unwrap_or_else(|_| HeaderValue::from_static(""))
}

/// An address in a header. Letters that may not stand there are written as browsers do it.
fn address(v: &HeaderValue) -> String {
    let mut out = String::new();
    for b in v.as_bytes() {
        if b.is_ascii() { out.push(char::from(*b)) } else { out += &format!("%{b:02X}") }
    }
    out
}

/// These headers are only meant for the next one in the line.
fn near(name: &HeaderName) -> bool {
    let name = name.as_str();
    matches!(name, "connection" | "keep-alive" | "te" | "trailer" | "transfer-encoding" | "upgrade") || name.starts_with("proxy-")
}

/// Only this computer may use it. A website on the internet cannot reach in through a name that points here.
fn known(q: &HeaderMap) -> bool {
    HERE.is_match(&said(q, &header::HOST))
}

/// Our own address, as the browser has written it
fn ours(q: &HeaderMap) -> String {
    format!("http://{}", said(q, &header::HOST))
}

/// Is this answer a page of its own, and not a piece of HTML that a script asked for to put it into a page?
fn whole(q: &HeaderMap, html: &[u8]) -> bool {
    static BEGINS: LazyLock<bytes::Regex> =
        LazyLock::new(|| raw(r"\A[\s\xa0\xef\xbb\xbf]*(?:<!--(?s:.)*?-->[\s\xa0]*)*<(?:!doctype|html|head)\b"));
    let dest = said(q, &HeaderName::from_static("sec-fetch-dest"));
    if !dest.is_empty() && dest != "empty" {
        return matches!(dest.as_str(), "document" | "iframe" | "frame" | "embed" | "object");
    }
    let by_script = !said(q, &HeaderName::from_static("x-requested-with")).is_empty();
    let wants = said(q, &header::ACCEPT).contains("text/html") && !by_script;
    // With a service worker in between, a page is asked for by a script as well.
    if dest.is_empty() { wants || BEGINS.is_match(html) } else { wants && BEGINS.is_match(html) }
}

/// Cookies for "Secure" or for another name would not come back to us.
fn cookie(text: &str) -> String {
    let starts = |s: &str, with: &str| s.get(..with.len()).is_some_and(|s| s.eq_ignore_ascii_case(with));
    let fixed = starts(text, "__secure-") || starts(text, "__host-");
    let mut parts = text.split(';');
    let mut out = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let bare = part.trim_start_matches(js::is_space);
        if starts(bare, "domain=") || (!fixed && bare.eq_ignore_ascii_case("secure")) {
            continue;
        }
        if !fixed && starts(bare, "samesite=none") {
            out += "; SameSite=Lax";
            out += &bare["samesite=none".len()..];
        } else {
            out.push(';');
            out += part;
        }
    }
    out
}

/// Unpacks what a server has packed, piece by piece.
enum Unpack {
    Nothing,
    Gzip(Box<MultiGzDecoder<Vec<u8>>>),
    Zlib(Box<ZlibDecoder<Vec<u8>>>),
    Brotli(Box<DecompressorWriter<Vec<u8>>>),
}

impl Unpack {
    fn new(kind: &str) -> Option<Unpack> {
        Some(match js::trim(kind).to_ascii_lowercase().as_str() {
            "" => Unpack::Nothing,
            "gzip" | "x-gzip" => Unpack::Gzip(Box::new(MultiGzDecoder::new(Vec::new()))),
            "deflate" => Unpack::Zlib(Box::new(ZlibDecoder::new(Vec::new()))),
            "br" => Unpack::Brotli(Box::new(DecompressorWriter::new(Vec::new(), 16384))),
            _ => return None,
        })
    }

    fn add(&mut self, piece: Bytes) -> io::Result<Bytes> {
        fn through<W: Write>(way: &mut W, piece: &[u8], out: impl Fn(&mut W) -> &mut Vec<u8>) -> io::Result<Bytes> {
            way.write_all(piece)?;
            way.flush()?;
            Ok(std::mem::take(out(way)).into())
        }
        match self {
            Unpack::Nothing => Ok(piece),
            Unpack::Gzip(way) => through(way, &piece, |way| way.get_mut()),
            Unpack::Zlib(way) => through(way, &piece, |way| way.get_mut()),
            Unpack::Brotli(way) => through(way, &piece, |way| way.get_mut()),
        }
    }

    /// The last piece. It is an error if something is missing.
    fn end(&mut self) -> io::Result<Bytes> {
        let rest = match self {
            Unpack::Nothing => return Ok(Bytes::new()),
            Unpack::Gzip(way) => way.try_finish().map(|()| way.get_mut()),
            Unpack::Zlib(way) => way.try_finish().map(|()| way.get_mut()),
            Unpack::Brotli(way) => way.close().map(|()| way.get_mut()),
        };
        Ok(std::mem::take(rest?).into())
    }
}

/// The text of a page, piece by piece
struct Pieces {
    from: Incoming,
    unpack: Unpack,
    begun: bool,
    ended: bool,
    site: Url,
}

impl Pieces {
    /// Nothing means that this was all.
    async fn next(&mut self) -> Result<Option<Bytes>> {
        while !self.ended {
            let piece = match self.from.frame().await {
                Some(Ok(frame)) => match frame.into_data() {
                    Ok(data) if !data.is_empty() => {
                        self.begun = true;
                        self.unpack.add(data)?
                    }
                    _ => continue,
                },
                Some(Err(e)) => return Err(Error::new(web::reason(&e, &self.site))),
                None => {
                    self.ended = true;
                    if self.begun { self.unpack.end()? } else { Bytes::new() }
                }
            };
            if !piece.is_empty() {
                return Ok(Some(piece));
            }
        }
        Ok(None)
    }
}

/// Stands in front of the website `to`. Port 0 means any that is free. `on` hears about every answer that did not come.
pub async fn serve(to: &str, script: Script, port: u16, on: Say) -> Result<Server> {
    let front = Arc::new(Front { site: Url::parse(to)?, script, on, web: web::client()?, ended: CancellationToken::new() });
    let handler = move |q| {
        let front = front.clone();
        Box::pin(async move { front.answer(q).await }) as BoxFuture<'static, _>
    };
    Server::on(port, Arc::new(handler)).await
}

/// What stands in front of the website
struct Front {
    site: Url,
    script: Script,
    on: Say,
    web: Client,
    ended: CancellationToken,
}

impl Drop for Front {
    fn drop(&mut self) {
        self.ended.cancel();
    }
}

fn status(status: StatusCode, body: Body) -> Response<Body> {
    let mut a = Response::new(body);
    *a.status_mut() = status;
    a
}

impl Front {
    async fn answer(&self, q: Request<Incoming>) -> Response<Body> {
        let live =
            said(q.headers(), &header::CONNECTION).to_ascii_lowercase().contains("upgrade") && q.headers().contains_key(header::UPGRADE);
        if !known(q.headers()) {
            return status(StatusCode::FORBIDDEN, full(if live { "" } else { "This server is only for the computer it runs on.\n" }));
        }
        let what = format!("{} {}", q.method(), q.uri());
        let did = if live { self.connect(q).await } else { self.pass(q, &what).await };
        did.unwrap_or_else(|e| {
            (self.on)(&format!("{what}: {e}"));
            let text = format!("{} does not answer: {e}\n", self.site.origin().ascii_serialization());
            answer(502, "text/plain; charset=utf-8", text)
        })
    }

    /// The same question, asked by us.
    fn question(&self, method: Method, path: &str, theirs: &HeaderMap, body: Body) -> Result<Request<Body>> {
        let (host, origin) = (&self.site[Position::BeforeHost..Position::AfterPort], self.site.origin().ascii_serialization());
        let uri = format!("{}://{host}{path}", self.site.scheme());
        let nothing = body.is_end_stream() && matches!(method, Method::POST | Method::PUT | Method::PATCH);
        let mut q = Request::builder().method(method).uri(uri).body(body).map_err(|e| Error::new(e.to_string()))?;
        let headers = q.headers_mut();
        for (name, value) in theirs.iter().filter(|(name, _)| !near(name)) {
            headers.append(name, value.clone());
        }
        // Some servers want to be told that nothing follows where something could.
        if nothing {
            headers.insert(header::CONTENT_LENGTH, HeaderValue::from_static("0"));
        }
        headers.insert(header::HOST, value(host));
        headers.insert(header::ACCEPT_ENCODING, HeaderValue::from_static("identity"));
        // Many websites only trust questions that come from themselves.
        for name in [header::ORIGIN, header::REFERER] {
            if let Some(rest) = said(theirs, &name).strip_prefix(&ours(theirs)) {
                headers.insert(name, value(&format!("{origin}{rest}")));
            }
        }
        Ok(q)
    }

    async fn ask(&self, q: Request<Body>) -> Result<Response<Incoming>> {
        self.web.request(q).await.map_err(|e| Error::new(web::reason(&e, &self.site)))
    }

    /// The headers of an answer, as the browser gets them.
    fn back(&self, q: &HeaderMap, theirs: &HeaderMap) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, v) in
            theirs.iter().filter(|(name, _)| !near(name) && *name != header::STRICT_TRANSPORT_SECURITY && *name != header::ALT_SVC)
        {
            headers.append(
                name,
                if name == header::SET_COOKIE {
                    value(&cookie(&v.as_bytes().iter().copied().map(char::from).collect::<String>()))
                } else {
                    v.clone()
                },
            );
        }
        // Only the very same address: http://localhost:300 is also the beginning of http://localhost:3000.
        let to = headers.get(header::LOCATION).and_then(|to| Url::parse(&address(to)).ok());
        if let Some(to) = to.filter(|to| to.origin() == self.site.origin()) {
            headers.insert(header::LOCATION, value(&(ours(q) + &after_host(&to))));
        }
        headers
    }

    async fn pass(&self, q: Request<Incoming>, what: &str) -> Result<Response<Body>> {
        let (head, body) = q.into_parts();
        let path = head.uri.path_and_query().map_or("/", |p| p.as_str());
        let body = body.map_err(|e| Error::new(e.to_string())).boxed();
        let (theirs, body) = self.ask(self.question(head.method.clone(), path, &head.headers, body)?).await?.into_parts();
        let headers = self.back(&head.headers, &theirs.headers);
        let empty = head.method == Method::HEAD || matches!(theirs.status.as_u16(), 204 | 206 | 304);
        let unpack = Unpack::new(&said(&headers, &header::CONTENT_ENCODING));
        let site = self.site.clone();
        if let Some(unpack) = unpack.filter(|_| !empty && PAGE.is_match(&said(&headers, &header::CONTENT_TYPE))) {
            let pieces = Pieces { from: body, unpack, begun: false, ended: false, site };
            return self.page(&head.headers, theirs.status, headers, pieces, what).await;
        }
        let mut a = status(theirs.status, body.map_err(move |e| Error::new(web::reason(&e, &site))).boxed());
        *a.headers_mut() = headers;
        Ok(a)
    }

    /// Sends the page on, with the script in it.
    async fn page(
        &self,
        q: &HeaderMap,
        code: StatusCode,
        mut headers: HeaderMap,
        mut pieces: Pieces,
        what: &str,
    ) -> Result<Response<Body>> {
        // The first piece is big enough to know where the script goes, or there is no more.
        let mut start = Vec::new();
        while start.len() < MUCH && (start.len() < LITTLE || place(&start).is_none()) {
            let Some(piece) = pieces.next().await? else { break };
            start.extend_from_slice(&piece);
        }
        let script = if whole(q, &start) { (self.script)().await } else { String::new() };
        let script = js::trim(&script);
        if !script.is_empty() {
            let at = place(&start).unwrap_or_default();
            with_script(&mut headers, &start, script);
            start.splice(at..at, format!("<script>{script}</script>").into_bytes());
        }
        let packed = !matches!(pieces.unpack, Unpack::Nothing);
        if packed {
            headers.remove(header::CONTENT_ENCODING);
        }
        if packed || !script.is_empty() {
            headers.remove(header::CONTENT_LENGTH);
        }
        let mut a = status(code, flow(start.into(), pieces, self.on.clone(), what.to_string()));
        *a.headers_mut() = headers;
        Ok(a)
    }

    /// Live connections, such as the ones that reload a page while somebody works on it.
    async fn connect(&self, mut q: Request<Incoming>) -> Result<Response<Body>> {
        let here = upgrade::on(&mut q);
        let path = q.uri().path_and_query().map_or("/", |p| p.as_str());
        let mut ask = self.question(q.method().clone(), path, q.headers(), full(""))?;
        ask.headers_mut().insert(header::CONNECTION, HeaderValue::from_static("Upgrade"));
        ask.headers_mut().insert(header::UPGRADE, value(&said(q.headers(), &header::UPGRADE)));
        let mut theirs = self.ask(ask).await?;
        let mut a = status(theirs.status(), full(""));
        if theirs.status() != StatusCode::SWITCHING_PROTOCOLS {
            a.headers_mut().insert(header::CONNECTION, HeaderValue::from_static("close"));
            return Ok(a);
        }
        *a.headers_mut() = theirs.headers().clone();
        let (there, ended) = (upgrade::on(&mut theirs), self.ended.clone());
        tokio::spawn(async move {
            let talk = async {
                let (here, there) = tokio::try_join!(here, there).ok()?;
                tokio::io::copy_bidirectional(&mut TokioIo::new(here), &mut TokioIo::new(there)).await.ok()
            };
            tokio::select! { _ = talk => {}, () = ended.cancelled() => {} }
        });
        Ok(a)
    }
}

/// What a page has to say about itself as soon as our script is in it.
fn with_script(headers: &mut HeaderMap, start: &[u8], script: &str) {
    static CHARSET: LazyLock<bytes::Regex> = LazyLock::new(|| raw(r#"<meta[^>]*?charset[\s\xa0]*=[\s\xa0]*["']?[\s\xa0]*([\w-]+)"#));
    // The script moves the page's own word about its charset too far down. So we say it.
    let kind = said(headers, &header::CONTENT_TYPE);
    let charset = CHARSET.captures(&start[..start.len().min(LITTLE)]).map(|m| String::from_utf8_lossy(&m[1]).into_owned());
    if let Some(charset) = charset.filter(|_| !kind.to_ascii_lowercase().contains("charset=")) {
        let kind = js::trim_end(&kind);
        headers.insert(header::CONTENT_TYPE, value(&format!("{}; charset={charset}", kind.strip_suffix(';').unwrap_or(kind))));
    }
    let hash = BASE64_STANDARD.encode(Sha256::digest(script));
    for name in POLICIES {
        let policy = said(headers, &name);
        if !policy.is_empty() {
            headers.insert(name, value(&allow(&policy, &hash)));
        }
    }
    // With new fixes it is a new page.
    headers.remove(header::ETAG);
    headers.remove(header::LAST_MODIFIED);
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
}

/// The first piece, and then everything else as soon as it comes.
fn flow(first: Bytes, pieces: Pieces, on: Say, what: String) -> Body {
    let all = stream::try_unfold((Some(first), pieces, on, what), |(first, mut pieces, on, what)| async move {
        let piece = match first {
            Some(first) => Some(first),
            None => pieces.next().await.inspect_err(|e| on(&format!("{what}: {e}")))?,
        };
        Ok::<_, Error>(piece.map(|piece| (Frame::data(piece), (None, pieces, on, what))))
    });
    StreamBody::new(all).boxed()
}
