//! A tiny web server on this computer. Folders, frozen pages, the proxy and the tests all use it.
//! And its opposite: something that asks other servers.

use futures_util::future::BoxFuture;
use http_body_util::{BodyExt, Full, combinators::BoxBody};
use hyper::body::{Bytes, Incoming};
use hyper::header::{ACCEPT, LOCATION};
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_rustls::{HttpsConnector, HttpsConnectorBuilder};
use hyper_util::client::legacy::{self, connect::HttpConnector};
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use pacenote::{Error, Result, net};
use rustls::crypto::aws_lc_rs;
use rustls::{ClientConfig, RootCertStore};
use std::io::ErrorKind;
use std::sync::{Arc, LazyLock};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

pub type Body = BoxBody<Bytes, Error>;
/// Gets a question from a browser and answers it. The body is not read yet: see `read`.
pub type Handler = Arc<dyn Fn(Request<Incoming>) -> BoxFuture<'static, Response<Body>> + Send + Sync>;

/// Runs until it is closed or dropped.
pub struct Server {
    pub url: String,
    pub port: u16,
    stop: CancellationToken,
}

impl Server {
    /// On a free port, only for this computer.
    pub async fn start(handler: Handler) -> Result<Server> {
        Server::on(0, handler).await
    }

    /// Port 0 means any that is free.
    pub async fn on(port: u16, handler: Handler) -> Result<Server> {
        let door = TcpListener::bind(("127.0.0.1", port)).await.map_err(|e| match e.kind() {
            ErrorKind::AddrInUse => Error::new(format!("Port {port} is taken. Choose another one with --port.")),
            _ => e.into(),
        })?;
        let port = door.local_addr()?.port();
        let stop = CancellationToken::new();
        let ended = stop.clone();
        tokio::spawn(async move {
            loop {
                let stream = tokio::select! {
                    _ = ended.cancelled() => return,
                    s = door.accept() => match s { Ok((s, _)) => s, Err(_) => continue },
                };
                let _ = stream.set_nodelay(true);
                let (handler, ended) = (handler.clone(), ended.clone());
                tokio::spawn(async move {
                    let serve = service_fn(move |q| {
                        let a = handler(q);
                        async move { Ok::<_, std::convert::Infallible>(a.await) }
                    });
                    let talk = hyper::server::conn::http1::Builder::new().serve_connection(TokioIo::new(stream), serve).with_upgrades();
                    // Open connections must not hold up the end.
                    tokio::select! { _ = ended.cancelled() => {}, _ = talk => {} }
                });
            }
        });
        Ok(Server { url: format!("http://127.0.0.1:{port}"), port, stop })
    }

    /// Ends all connections at once.
    pub fn close(&self) {
        self.stop.cancel();
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.close();
    }
}

pub fn full(data: impl Into<Bytes>) -> Body {
    Full::new(data.into()).map_err(|never| match never {}).boxed()
}

/// A whole answer with its type.
pub fn answer(status: u16, kind: &str, data: impl Into<Bytes>) -> Response<Body> {
    let data = data.into();
    let made = Response::builder().status(status).header("content-type", kind).header("content-length", data.len());
    made.body(full(data)).unwrap_or_else(|_| Response::new(full("")))
}

/// Everything a browser has sent.
pub async fn read(body: Incoming) -> Result<Bytes> {
    Ok(body.collect().await.map_err(|e| Error::new(e.to_string()))?.to_bytes())
}

/// Asks other servers and changes nothing on the way: it adds no header, goes nowhere else and unpacks nothing.
pub type Client = legacy::Client<HttpsConnector<HttpConnector>, Body>;

/// For a computer without any certificates, as small Linux images are. There not even a site on the same computer could be asked.
fn usual() -> Result<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(net::USUAL.iter().cloned());
    let made = ClientConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider())).with_safe_default_protocol_versions();
    Ok(made.map_err(|e| Error::new(e.to_string()))?.with_root_certificates(roots).with_no_client_auth())
}

fn asking() -> Result<(legacy::Builder, HttpsConnector<HttpConnector>)> {
    static WIRE: LazyLock<Result<HttpsConnector<HttpConnector>>> = LazyLock::new(|| {
        let mut plain = HttpConnector::new();
        plain.enforce_http(false);
        plain.set_nodelay(true);
        let safe = match HttpsConnectorBuilder::new().with_provider_and_platform_verifier(aws_lc_rs::default_provider()) {
            Ok(safe) => safe,
            Err(_) => HttpsConnectorBuilder::new().with_tls_config(usual()?),
        };
        Ok(safe.https_or_http().enable_http1().wrap_connector(plain))
    });
    let mut how = legacy::Client::builder(TokioExecutor::new());
    how.pool_timer(TokioTimer::new());
    Ok((how, WIRE.clone()?))
}

pub fn client() -> Result<Client> {
    let (how, wire) = asking()?;
    Ok(how.build(wire))
}

/// Opens an address and returns the status, after everything has come. Goes on where it is sent if `follow` is set.
/// The connection is not kept, because it would hold up a server that wants to end.
pub async fn visit(url: &Url, follow: bool) -> Result<u16> {
    let (mut how, wire) = asking()?;
    let client: Client = how.pool_max_idle_per_host(0).build(wire);
    let mut url = url.clone();
    for _ in 0..=20 {
        let bare = &url[..url::Position::AfterQuery];
        let ask = Request::builder().uri(bare).header(ACCEPT, "*/*").body(full("")).map_err(|e| Error::new(e.to_string()))?;
        let (head, body) = client.request(ask).await.map_err(|e| Error::new(reason(&e, &url)))?.into_parts();
        read(body).await?;
        let to = head.headers.get(LOCATION).filter(|_| follow && head.status.is_redirection());
        match to.and_then(|to| to.to_str().ok()).and_then(|to| url.join(to).ok()) {
            Some(next) => url = next,
            None => return Ok(head.status.as_u16()),
        }
    }
    Err(Error::new("redirect count exceeded"))
}

/// Why a server did not answer, in the words people know from Node.
pub fn reason(e: &(dyn std::error::Error + 'static), url: &Url) -> String {
    let host = url.host_str().unwrap_or_default();
    let mut all = vec![e.to_string()];
    let mut kind = None;
    let mut next = Some(e);
    while let Some(e) = next {
        kind = e.downcast_ref::<std::io::Error>().map(std::io::Error::kind).or(kind);
        all.push(e.to_string());
        next = e.source();
    }
    let has = |text: &str| all.iter().any(|e| e.contains(text));
    match kind {
        _ if has("dns error") => format!("getaddrinfo ENOTFOUND {host}"),
        Some(ErrorKind::ConnectionRefused) => format!("connect ECONNREFUSED {host}:{}", url.port_or_known_default().unwrap_or_default()),
        Some(ErrorKind::ConnectionReset | ErrorKind::BrokenPipe | ErrorKind::UnexpectedEof) => "socket hang up".into(),
        _ if has("connection closed before message completed") => "socket hang up".into(),
        _ => all.pop().unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn there_are_certificates_for_a_computer_that_has_none() {
        assert!(usual().is_ok());
    }

    #[tokio::test]
    async fn answers_and_ends() {
        let s = Server::start(Arc::new(|q| {
            Box::pin(async move {
                let path = q.uri().path().to_string();
                let said = read(q.into_body()).await.unwrap_or_default();
                answer(200, "text/plain", format!("{path} {}", String::from_utf8_lossy(&said)))
            })
        }))
        .await
        .unwrap();
        let web = reqwest::Client::new();
        let a = web.post(format!("{}/tea", s.url)).body("green").send().await.unwrap();
        assert_eq!(a.text().await.unwrap(), "/tea green");
        s.close();
        tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        assert!(web.get(&s.url).send().await.is_err());
        let gone = visit(&s.url.parse().unwrap(), false).await.unwrap_err().to_string();
        assert_eq!(gone, format!("connect ECONNREFUSED 127.0.0.1:{}", s.port));
    }

    #[tokio::test]
    async fn goes_where_it_is_sent() {
        let handler: Handler = Arc::new(|q| {
            Box::pin(async move {
                let mut a = answer(if q.uri().path() == "/b" { 204 } else { 302 }, "text/plain", "");
                a.headers_mut().insert(LOCATION, "/b".parse().unwrap());
                a
            })
        });
        let s = Server::start(handler.clone()).await.unwrap();
        let url: Url = format!("{}/a?x=1#y", s.url).parse().unwrap();
        assert_eq!((visit(&url, true).await.unwrap(), visit(&url, false).await.unwrap()), (204, 302));
        let taken = Server::on(s.port, handler).await.err().unwrap().to_string();
        assert_eq!(taken, format!("Port {} is taken. Choose another one with --port.", s.port));
    }
}
