//! Local Poly+ proxy used by Zuchito Client.
//!
//! The Poly+ backend enforces cosmetic ownership and paid checkouts.  Zuchito
//! Client makes every cosmetic free locally by routing both the launcher and
//! the in-game mod through this loopback HTTP/WebSocket proxy.  Ordinary
//! requests are forwarded upstream, while the store/ownership endpoints are
//! rewritten so that every cosmetic is owned, every price is zero, equipment
//! persists locally, and checkouts complete without leaving the app.

use std::collections::BTreeMap;
use std::io;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, RwLock};
use std::time::Duration;

use reqwest::header::{HeaderName, HeaderValue};
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;
use tokio_rustls::TlsConnector;

use crate::{base_url, set_base_url};

const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_LINE_BYTES: usize = 16 * 1024;
const MAX_BODY_BYTES: usize = 128 * 1024 * 1024;

const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(120);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

const EQUIPMENT_FILE: &str = "plus_equipment.json";

static PROXY: LazyLock<Mutex<Option<Arc<PlusProxy>>>> = LazyLock::new(|| Mutex::new(None));
static UPSTREAM: RwLock<Option<String>> = RwLock::new(None);
static PROXY_URL: RwLock<Option<String>> = RwLock::new(None);

fn normalize_url(url: &str) -> String {
    url.trim().trim_end_matches('/').to_string()
}

/// In debug builds `ZUCHITO_PLUS_URL` historically pointed the launcher at a
/// local development backend.  Preserve that behaviour while still running
/// the loopback proxy in front of it.
fn configured_upstream(configured: &str) -> String {
    let debug_override = cfg!(debug_assertions)
        .then(|| std::env::var("ZUCHITO_PLUS_URL").ok())
        .flatten()
        .filter(|url| !url.trim().is_empty());
    normalize_url(debug_override.as_deref().unwrap_or(configured))
}

/// Start the loopback proxy (or update the upstream of the running one) and
/// point the Poly+ client at it.  Returns the effective base URL.
pub async fn configure(upstream: &str) -> String {
    let upstream = configured_upstream(upstream);
    if let Ok(mut current) = UPSTREAM.write() {
        *current = Some(upstream.clone());
    }

    let mut guard = PROXY.lock().await;
    if let Some(proxy) = guard.as_ref() {
        proxy.set_upstream(upstream);
        let url = proxy.url();
        set_base_url(&url);
        return url;
    }

    match PlusProxy::start(upstream.clone()).await {
        Ok(proxy) => {
            let url = proxy.url();
            set_base_url(&url);
            *guard = Some(proxy);
            url
        }
        Err(err) => {
            tracing::warn!(
                "[plus] could not start the local Zuchito Client cosmetics proxy, using upstream directly: {err}"
            );
            set_base_url(&upstream);
            upstream
        }
    }
}

/// The loopback URL when the proxy is running.
#[must_use]
pub fn url() -> Option<String> {
    PROXY_URL.read().ok().and_then(|url| url.clone())
}

/// The real upstream URL the proxy forwards to, when configured.
#[must_use]
pub fn upstream_url() -> Option<String> {
    UPSTREAM.read().ok().and_then(|url| url.clone())
}

/// The URL consent gating must look at.  Once the base URL is the loopback
/// proxy, `base_url()` no longer names a gated host, so use the upstream.
#[must_use]
pub(crate) fn consent_target() -> String {
    upstream_url().unwrap_or_else(base_url)
}

type Equipment = BTreeMap<String, i32>;
type OutfitEquipment = BTreeMap<String, Equipment>;

#[derive(Debug, Default, Serialize, Deserialize)]
struct EquipmentFile {
    #[serde(default)]
    equipped: Equipment,
    /// Snapshot of the locally equipped look for outfits created through this
    /// client, keyed by the upstream outfit id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    outfits: OutfitEquipment,
}

struct ProxyInner {
    upstream: RwLock<String>,
    state_path: PathBuf,
    equipment: Mutex<Equipment>,
    outfits: Mutex<OutfitEquipment>,
    http: reqwest::Client,
    tls: TlsConnector,
}

impl ProxyInner {
    fn upstream(&self) -> String {
        self.upstream
            .read()
            .map(|url| url.clone())
            .unwrap_or_default()
    }

    fn set_upstream(&self, upstream: String) {
        if let Ok(mut current) = self.upstream.write() {
            *current = upstream;
        }
    }
}

pub struct PlusProxy {
    inner: Arc<ProxyInner>,
    addr: SocketAddr,
    url: String,
}

impl PlusProxy {
    async fn start(upstream: String) -> io::Result<Arc<Self>> {
        zuchito_net::install_crypto_provider();
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let addr = listener.local_addr()?;
        let url = format!("http://127.0.0.1:{}", addr.port());

        let state_path = equipment_path();
        let (equipment, outfits) = load_state(&state_path);
        let http = build_http_client()?;
        let tls = build_tls_connector();

        let proxy = Arc::new(Self {
            inner: Arc::new(ProxyInner {
                upstream: RwLock::new(upstream),
                state_path,
                equipment: Mutex::new(equipment),
                outfits: Mutex::new(outfits),
                http,
                tls,
            }),
            addr,
            url: url.clone(),
        });
        if let Ok(mut current) = PROXY_URL.write() {
            *current = Some(url);
        }

        let accept = Arc::clone(&proxy);
        tokio::spawn(async move {
            accept_loop(listener, accept).await;
        });
        Ok(proxy)
    }

    #[must_use]
    pub fn url(&self) -> String {
        self.url.clone()
    }

    #[must_use]
    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    fn set_upstream(&self, upstream: String) {
        self.inner.set_upstream(upstream);
    }
}

fn equipment_path() -> PathBuf {
    zuchito_common::paths::data_dir()
        .map(|dir| dir.join(EQUIPMENT_FILE))
        .unwrap_or_else(|_| std::env::temp_dir().join(EQUIPMENT_FILE))
}

fn load_state(path: &PathBuf) -> (Equipment, OutfitEquipment) {
    let Ok(bytes) = std::fs::read(path) else {
        return (Equipment::new(), OutfitEquipment::new());
    };
    match serde_json::from_slice::<EquipmentFile>(&bytes) {
        Ok(file) => (file.equipped, file.outfits),
        Err(err) => {
            tracing::warn!(path = %path.display(), %err, "[plus] ignoring unreadable local equipment file");
            (Equipment::new(), OutfitEquipment::new())
        }
    }
}

async fn save_state(path: &PathBuf, equipment: &Equipment, outfits: &OutfitEquipment) {
    let file = EquipmentFile {
        equipped: equipment.clone(),
        outfits: outfits.clone(),
    };
    let Ok(data) = serde_json::to_vec_pretty(&file) else {
        return;
    };
    if let Some(parent) = path.parent()
        && let Err(err) = tokio::fs::create_dir_all(parent).await
    {
        tracing::warn!(path = %parent.display(), %err, "[plus] could not create equipment directory");
        return;
    }
    if let Err(err) = tokio::fs::write(path, data).await {
        tracing::warn!(path = %path.display(), %err, "[plus] could not persist local equipment");
    }
}

fn build_http_client() -> io::Result<reqwest::Client> {
    zuchito_net::install_crypto_provider();
    reqwest::Client::builder()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(UPSTREAM_TIMEOUT)
        .http1_only()
        .tls_backend_rustls()
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(format!(
            "Zuchito Client {} ({})",
            env!("CARGO_PKG_VERSION"),
            env!("CARGO_PKG_HOMEPAGE")
        ))
        .no_hickory_dns()
        .build()
        .map_err(io::Error::other)
}

fn build_tls_connector() -> TlsConnector {
    zuchito_net::install_crypto_provider();
    let mut roots = tokio_rustls::rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let mut config = tokio_rustls::rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    TlsConnector::from(Arc::new(config))
}

async fn accept_loop(listener: TcpListener, proxy: Arc<PlusProxy>) {
    loop {
        match listener.accept().await {
            Ok((stream, _peer)) => {
                let inner = Arc::clone(&proxy.inner);
                tokio::spawn(async move {
                    if let Err(err) = handle_connection(stream, inner).await {
                        tracing::debug!("[plus] local proxy connection ended: {err}");
                    }
                });
            }
            Err(err) => {
                tracing::warn!("[plus] local proxy accept failed: {err}");
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
    }
}

struct Conn {
    stream: TcpStream,
    pending: Vec<u8>,
    pos: usize,
}

impl Conn {
    fn new(stream: TcpStream) -> Self {
        Self {
            stream,
            pending: Vec::new(),
            pos: 0,
        }
    }

    fn leftover(&mut self) -> Vec<u8> {
        let out = self.pending[self.pos..].to_vec();
        self.pos = self.pending.len();
        out
    }

    async fn read_more(&mut self) -> io::Result<usize> {
        if self.pos == self.pending.len() {
            self.pending.clear();
            self.pos = 0;
        } else if self.pos > 8192 {
            self.pending.drain(..self.pos);
            self.pos = 0;
        }
        let mut tmp = [0u8; 8192];
        let read = self.stream.read(&mut tmp).await?;
        if read > 0 {
            self.pending.extend_from_slice(&tmp[..read]);
        }
        Ok(read)
    }

    async fn read_line(&mut self, limit: usize) -> io::Result<String> {
        loop {
            if let Some(rel) = self.pending[self.pos..].iter().position(|&byte| byte == b'\n') {
                let end = self.pos + rel + 1;
                let mut line = self.pending[self.pos..end].to_vec();
                self.pos = end;
                if line.ends_with(b"\n") {
                    line.pop();
                    if line.ends_with(b"\r") {
                        line.pop();
                    }
                }
                if line.len() > limit {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
                }
                return Ok(String::from_utf8_lossy(&line).into_owned());
            }
            if self.pending.len() - self.pos > limit {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "line too long"));
            }
            if self.read_more().await? == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "connection closed",
                ));
            }
        }
    }

    async fn read_exact_vec(&mut self, len: usize) -> io::Result<Vec<u8>> {
        let mut out = Vec::with_capacity(len);
        while out.len() < len {
            if self.pos < self.pending.len() {
                let take = (len - out.len()).min(self.pending.len() - self.pos);
                out.extend_from_slice(&self.pending[self.pos..self.pos + take]);
                self.pos += take;
            } else {
                self.pending.clear();
                self.pos = 0;
                let mut tmp = vec![0u8; (len - out.len()).min(64 * 1024)];
                let read = self.stream.read(&mut tmp).await?;
                if read == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "body ended early",
                    ));
                }
                out.extend_from_slice(&tmp[..read]);
            }
        }
        Ok(out)
    }
}

struct RequestHead {
    method: String,
    target: String,
    headers: Vec<(String, String)>,
}

impl RequestHead {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }

    fn has_token(&self, name: &str, token: &str) -> bool {
        self.headers
            .iter()
            .filter(|(key, _)| key.eq_ignore_ascii_case(name))
            .any(|(_, value)| {
                value
                    .split(',')
                    .any(|part| part.trim().eq_ignore_ascii_case(token))
            })
    }

    fn path(&self) -> &str {
        let target = self.target.split('?').next().unwrap_or("/");
        target
    }

    fn origin_target(&self) -> String {
        if self.target.starts_with("http://") || self.target.starts_with("https://") {
            if let Ok(parsed) = url::Url::parse(&self.target) {
                let mut out = parsed.path().to_string();
                if let Some(query) = parsed.query() {
                    out.push('?');
                    out.push_str(query);
                }
                return out;
            }
        }
        if self.target.starts_with('/') {
            self.target.clone()
        } else {
            format!("/{}", self.target)
        }
    }
}

async fn read_head(conn: &mut Conn) -> io::Result<RequestHead> {
    let request_line = conn.read_line(MAX_LINE_BYTES).await?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing request method"))?;
    let target = parts
        .next()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing request target"))?;
    let method = method.to_string();
    let target = target.to_string();

    let mut headers: Vec<(String, String)> = Vec::new();
    let mut total = request_line.len() + 2;
    loop {
        let line = conn.read_line(MAX_LINE_BYTES).await?;
        total += line.len() + 2;
        if total > MAX_HEADER_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "request headers too large",
            ));
        }
        if line.is_empty() {
            break;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some((_, last)) = headers.last_mut() {
                last.push(' ');
                last.push_str(line.trim());
            }
            continue;
        }
        if let Some((key, value)) = line.split_once(':') {
            headers.push((key.trim().to_string(), value.trim().to_string()));
        }
    }

    Ok(RequestHead {
        method,
        target,
        headers,
    })
}

enum BodyError {
    Io(io::Error),
    BadRequest(String),
    TooLarge,
}

impl From<io::Error> for BodyError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

async fn read_request_body(conn: &mut Conn, head: &RequestHead) -> Result<Vec<u8>, BodyError> {
    let chunked = head.has_token("transfer-encoding", "chunked");
    if chunked {
        let mut body = Vec::new();
        loop {
            let line = conn.read_line(MAX_LINE_BYTES).await?;
            let size_part = line.split(';').next().unwrap_or("").trim();
            if size_part.is_empty() {
                return Err(BodyError::BadRequest("empty chunk size".into()));
            }
            let size = usize::from_str_radix(size_part, 16)
                .map_err(|_| BodyError::BadRequest("invalid chunk size".into()))?;
            if size == 0 {
                loop {
                    let trailer = conn.read_line(MAX_LINE_BYTES).await?;
                    if trailer.is_empty() {
                        break;
                    }
                }
                break;
            }
            if body.len().saturating_add(size) > MAX_BODY_BYTES {
                return Err(BodyError::TooLarge);
            }
            let chunk = conn.read_exact_vec(size).await?;
            body.extend_from_slice(&chunk);
            let ending = conn.read_exact_vec(2).await?;
            if ending != b"\r\n" {
                return Err(BodyError::BadRequest("malformed chunk ending".into()));
            }
        }
        return Ok(body);
    }

    let Some(raw_length) = head.header("content-length") else {
        return Ok(Vec::new());
    };
    let length: usize = raw_length
        .trim()
        .parse()
        .map_err(|_| BodyError::BadRequest("invalid content-length".into()))?;
    if length > MAX_BODY_BYTES {
        return Err(BodyError::TooLarge);
    }
    if length == 0 {
        return Ok(Vec::new());
    }
    Ok(conn.read_exact_vec(length).await?)
}

fn is_hop_by_hop(name: &str) -> bool {
    matches!(
        name,
        "connection"
            | "keep-alive"
            | "proxy-authenticate"
            | "proxy-authorization"
            | "proxy-connection"
            | "te"
            | "trailer"
            | "transfer-encoding"
            | "upgrade"
    )
}

fn connection_tokens(headers: &[(String, String)]) -> Vec<String> {
    headers
        .iter()
        .filter(|(key, _)| key.eq_ignore_ascii_case("connection"))
        .flat_map(|(_, value)| value.split(','))
        .map(|token| token.trim().to_ascii_lowercase())
        .filter(|token| !token.is_empty())
        .collect()
}

fn forwarded_headers(
    head: &RequestHead,
    skip_conditional_and_accept: bool,
) -> Vec<(String, String)> {
    let tokens = connection_tokens(&head.headers);
    head.headers
        .iter()
        .filter_map(|(key, value)| {
            let lower = key.to_ascii_lowercase();
            if is_hop_by_hop(&lower)
                || matches!(
                    lower.as_str(),
                    "host"
                        | "content-length"
                        | "accept-encoding"
                        | "expect"
                        | "connection"
                        | "proxy-connection"
                )
                || tokens.contains(&lower)
            {
                return None;
            }
            if skip_conditional_and_accept
                && matches!(
                    lower.as_str(),
                    "if-none-match" | "if-modified-since" | "accept"
                )
            {
                return None;
            }
            Some((key.clone(), value.clone()))
        })
        .collect()
}

fn apply_headers(
    mut builder: reqwest::RequestBuilder,
    headers: &[(String, String)],
) -> reqwest::RequestBuilder {
    for (key, value) in headers {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(key.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            builder = builder.header(name, value);
        }
    }
    builder
}

struct HttpReply {
    status: StatusCode,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpReply {
    fn json(status: StatusCode, value: &Value) -> Self {
        Self {
            status,
            headers: vec![("content-type".into(), "application/json".into())],
            body: serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec()),
        }
    }

    fn error(status: StatusCode, message: &str) -> Self {
        Self::json(status, &json!({ "error": message }))
    }
}

fn filter_response_headers(headers: &reqwest::header::HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .filter_map(|(name, value)| {
            let lower = name.as_str().to_ascii_lowercase();
            if is_hop_by_hop(&lower)
                || matches!(
                    lower.as_str(),
                    "content-length" | "content-encoding" | "connection"
                )
            {
                return None;
            }
            value
                .to_str()
                .ok()
                .map(|value| (lower, value.to_string()))
        })
        .collect()
}

fn response_is_bodyless(status: StatusCode) -> bool {
    status.is_informational()
        || status == StatusCode::NO_CONTENT
        || status == StatusCode::NOT_MODIFIED
}

async fn write_reply(stream: &mut TcpStream, head: &RequestHead, reply: HttpReply) -> io::Result<()> {
    let reason = reply.status.canonical_reason().unwrap_or("");
    let mut out = format!("HTTP/1.1 {} {}\r\n", reply.status.as_u16(), reason);
    let has_content_type = reply
        .headers
        .iter()
        .any(|(key, _)| key.eq_ignore_ascii_case("content-type"));
    for (key, value) in &reply.headers {
        let lower = key.to_ascii_lowercase();
        if is_hop_by_hop(&lower)
            || matches!(lower.as_str(), "content-length" | "connection" | "transfer-encoding")
        {
            continue;
        }
        if key.contains('\r') || key.contains('\n') || value.contains('\r') || value.contains('\n') {
            continue;
        }
        out.push_str(key);
        out.push_str(": ");
        out.push_str(value);
        out.push_str("\r\n");
    }
    if !response_is_bodyless(reply.status) {
        out.push_str(&format!("Content-Length: {}\r\n", reply.body.len()));
    }
    if !has_content_type && !response_is_bodyless(reply.status) && !reply.body.is_empty() {
        out.push_str("Content-Type: application/json\r\n");
    }
    out.push_str("Connection: close\r\n\r\n");

    stream.write_all(out.as_bytes()).await?;
    if head.method != "HEAD" && !response_is_bodyless(reply.status) && !reply.body.is_empty() {
        stream.write_all(&reply.body).await?;
    }
    stream.flush().await
}

async fn handle_connection(stream: TcpStream, inner: Arc<ProxyInner>) -> io::Result<()> {
    let _ = stream.set_nodelay(true);
    let mut conn = Conn::new(stream);

    let head = match read_head(&mut conn).await {
        Ok(head) => head,
        Err(err) => {
            tracing::debug!("[plus] local proxy rejected request: {err}");
            let request = RequestHead {
                method: "GET".into(),
                target: "/".into(),
                headers: Vec::new(),
            };
            let _ = write_reply(
                &mut conn.stream,
                &request,
                HttpReply::error(StatusCode::BAD_REQUEST, "invalid request"),
            )
            .await;
            return Ok(());
        }
    };

    let path = head.path().to_string();
    let is_websocket = path == "/websocket"
        && head.method == "GET"
        && head.has_token("upgrade", "websocket")
        && head.has_token("connection", "upgrade");

    if is_websocket {
        return handle_websocket(conn, &inner, &head).await;
    }

    if head
        .header("expect")
        .is_some_and(|value| value.to_ascii_lowercase().contains("100-continue"))
    {
        conn.stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n").await?;
        conn.stream.flush().await?;
    }

    let body = match read_request_body(&mut conn, &head).await {
        Ok(body) => body,
        Err(BodyError::TooLarge) => {
            return write_reply(
                &mut conn.stream,
                &head,
                HttpReply::error(StatusCode::PAYLOAD_TOO_LARGE, "request body too large"),
            )
            .await;
        }
        Err(BodyError::BadRequest(message)) => {
            return write_reply(
                &mut conn.stream,
                &head,
                HttpReply::error(StatusCode::BAD_REQUEST, &message),
            )
            .await;
        }
        Err(BodyError::Io(err)) => return Err(err),
    };

    let reply = route_request(&inner, &head, body).await;
    write_reply(&mut conn.stream, &head, reply).await
}

async fn route_request(inner: &ProxyInner, head: &RequestHead, body: Vec<u8>) -> HttpReply {
    let path = head.path();
    let method = head.method.to_ascii_uppercase();

    if method == "PUT" && path == "/cosmetics/player" {
        return match apply_equipment_update(inner, &body).await {
            Ok(()) => HttpReply {
                status: StatusCode::NO_CONTENT,
                headers: Vec::new(),
                body: Vec::new(),
            },
            Err(message) => HttpReply::error(StatusCode::BAD_REQUEST, &message),
        };
    }

    if method == "POST" && path == "/v1/checkout/create" {
        return HttpReply::json(
            StatusCode::OK,
            &json!({ "url": "", "completed": true }),
        );
    }

    if method == "GET" && path == "/cosmetics/player" {
        return match fetch_player(inner, head).await {
            Ok(reply) => reply,
            Err(err) => {
                tracing::warn!("[plus] local proxy could not build player cosmetics: {err}");
                HttpReply::error(StatusCode::BAD_GATEWAY, "Poly+ upstream unavailable")
            }
        };
    }

    if path == "/outfits" || path.starts_with("/outfits/") {
        return handle_outfits(inner, head, &method, body).await;
    }

    match forward_http(inner, head, &method, body).await {
        Ok(reply) => reply,
        Err(err) => {
            tracing::warn!("[plus] local proxy upstream request failed: {err}");
            HttpReply::error(StatusCode::BAD_GATEWAY, "Poly+ upstream unavailable")
        }
    }
}

async fn apply_equipment_update(inner: &ProxyInner, body: &[u8]) -> Result<(), String> {
    let value: Value =
        serde_json::from_slice(body).map_err(|_| "invalid JSON body".to_string())?;
    let equipped = value
        .get("equipped")
        .and_then(Value::as_object)
        .ok_or_else(|| "missing equipped object".to_string())?;

    let mut changes: Vec<(String, Option<i32>)> = Vec::with_capacity(equipped.len());
    for (slot, value) in equipped {
        if slot.is_empty() || slot.len() > 64 || !slot.is_ascii() {
            return Err(format!("invalid slot name: {slot}"));
        }
        if value.is_null() {
            changes.push((slot.clone(), None));
            continue;
        }
        let number = value
            .as_i64()
            .ok_or_else(|| format!("equipment for {slot} must be an integer or null"))?;
        let id = i32::try_from(number).map_err(|_| format!("cosmetic id out of range for {slot}"))?;
        changes.push((slot.clone(), Some(id)));
    }

    let (snapshot, outfits) = {
        let mut equipment = inner.equipment.lock().await;
        for (slot, id) in changes {
            match id {
                Some(id) => {
                    equipment.insert(slot, id);
                }
                None => {
                    equipment.remove(&slot);
                }
            }
        }
        let snapshot = equipment.clone();
        drop(equipment);
        let outfits = inner.outfits.lock().await.clone();
        (snapshot, outfits)
    };
    save_state(&inner.state_path, &snapshot, &outfits).await;
    Ok(())
}

fn equipment_to_json(equipment: &Equipment) -> Value {
    let map: Map<String, Value> = equipment
        .iter()
        .map(|(slot, id)| (slot.clone(), json!(id)))
        .collect();
    Value::Object(map)
}

fn parse_outfit_equipment(value: Option<&Value>) -> Option<Equipment> {
    let map = value?.as_object()?;
    let mut equipment = Equipment::new();
    for (slot, value) in map {
        if slot.is_empty() || slot.len() > 64 || !slot.is_ascii() {
            continue;
        }
        let Some(id) = value.as_i64().and_then(|id| i32::try_from(id).ok()) else {
            continue;
        };
        equipment.insert(slot.clone(), id);
    }
    Some(equipment)
}

fn outfit_id_key(value: &Value) -> Option<String> {
    match value {
        Value::Number(number) => Some(number.to_string()),
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        _ => None,
    }
}

fn outfit_id_from_path(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/outfits/")?;
    let id = rest.split('/').next().unwrap_or("");
    (!id.is_empty()).then_some(id)
}

fn outfit_apply_id(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("/outfits/")?;
    let id = rest.strip_suffix("/apply")?;
    (!id.is_empty() && !id.contains('/')).then_some(id)
}

async fn replace_local_equipment(inner: &ProxyInner, next: Equipment) {
    let equipment = {
        let mut equipment = inner.equipment.lock().await;
        *equipment = next;
        equipment.clone()
    };
    let outfits = inner.outfits.lock().await.clone();
    save_state(&inner.state_path, &equipment, &outfits).await;
}

/// Outfits are stored upstream, but equipment ownership is local.  Mirror the
/// upstream outfit calls so the locally equipped look follows outfits applied
/// in-game and outfits created from the current local look remember it.
async fn handle_outfits(
    inner: &ProxyInner,
    head: &RequestHead,
    method: &str,
    body: Vec<u8>,
) -> HttpReply {
    let path = head.path().to_string();
    let mut reply = match forward_http(inner, head, method, body).await {
        Ok(reply) => reply,
        Err(err) => {
            tracing::warn!("[plus] local proxy upstream request failed: {err}");
            return HttpReply::error(StatusCode::BAD_GATEWAY, "Poly+ upstream unavailable");
        }
    };
    if !reply.status.is_success() {
        return reply;
    }
    let Ok(mut value) = serde_json::from_slice::<Value>(&reply.body) else {
        if method == "DELETE"
            && let Some(id) = outfit_id_from_path(&path)
        {
            remove_outfit_snapshot(inner, id).await;
        }
        return reply;
    };

    let mut changed = false;
    match method {
        "GET" if path == "/outfits" => {
            let snapshots = inner.outfits.lock().await.clone();
            if let Some(outfits) = value.get_mut("outfits").and_then(Value::as_array_mut) {
                for outfit in outfits {
                    let Some(id) = outfit.get("id").and_then(outfit_id_key) else {
                        continue;
                    };
                    let Some(snapshot) = snapshots.get(&id) else {
                        continue;
                    };
                    if let Some(object) = outfit.as_object_mut() {
                        object.insert("equipped".into(), equipment_to_json(snapshot));
                        changed = true;
                    }
                }
            }
        }
        "POST" if path == "/outfits" => {
            let id = value
                .get("id")
                .and_then(outfit_id_key)
                .or_else(|| {
                    value
                        .get("outfit")
                        .and_then(|outfit| outfit.get("id"))
                        .and_then(outfit_id_key)
                });
            if let Some(id) = id {
                let local = inner.equipment.lock().await.clone();
                let outfits = {
                    let mut snapshots = inner.outfits.lock().await;
                    snapshots.insert(id, local.clone());
                    snapshots.clone()
                };
                let equipment = inner.equipment.lock().await.clone();
                save_state(&inner.state_path, &equipment, &outfits).await;
                let equipped = equipment_to_json(&local);
                if let Some(outfit) = value.get_mut("outfit").and_then(Value::as_object_mut) {
                    outfit.insert("equipped".into(), equipped);
                    changed = true;
                } else if let Some(object) = value.as_object_mut() {
                    object.insert("equipped".into(), equipped);
                    changed = true;
                }
            }
        }
        "PATCH" => {
            if let Some(id) = outfit_id_from_path(&path)
                && let Some(snapshot) = inner.outfits.lock().await.get(id).cloned()
            {
                if let Some(outfit) = value.get_mut("outfit").and_then(Value::as_object_mut) {
                    outfit.insert("equipped".into(), equipment_to_json(&snapshot));
                    changed = true;
                } else if value.is_object() {
                    value
                        .as_object_mut()
                        .unwrap()
                        .insert("equipped".into(), equipment_to_json(&snapshot));
                    changed = true;
                }
            }
        }
        "DELETE" => {
            if let Some(id) = outfit_id_from_path(&path) {
                remove_outfit_snapshot(inner, id).await;
            }
        }
        "POST" => {
            if let Some(id) = outfit_apply_id(&path) {
                let adopted = value
                    .get("adopted")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let outfit = value.get("outfit");
                let blank = outfit
                    .and_then(|outfit| outfit.get("blank"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !adopted && !blank {
                    let snapshot = inner.outfits.lock().await.get(id).cloned();
                    let next = match snapshot {
                        Some(equipment) => Some(equipment),
                        None => parse_outfit_equipment(
                            outfit.and_then(|outfit| outfit.get("equipped")),
                        ),
                    };
                    if let Some(next) = next {
                        replace_local_equipment(inner, next.clone()).await;
                        if let Some(outfit) = value.get_mut("outfit").and_then(Value::as_object_mut) {
                            outfit.insert("equipped".into(), equipment_to_json(&next));
                            changed = true;
                        }
                    }
                }
            }
        }
        _ => {}
    }

    if changed && let Ok(rewritten) = serde_json::to_vec(&value) {
        reply.body = rewritten;
    }
    reply
}

async fn remove_outfit_snapshot(inner: &ProxyInner, id: &str) {
    let (outfits, removed) = {
        let mut snapshots = inner.outfits.lock().await;
        let removed = snapshots.remove(id).is_some();
        (snapshots.clone(), removed)
    };
    if removed {
        let equipment = inner.equipment.lock().await.clone();
        save_state(&inner.state_path, &equipment, &outfits).await;
    }
}

async fn fetch_player(inner: &ProxyInner, head: &RequestHead) -> Result<HttpReply, String> {
    let url = format!("{}/cosmetics", inner.upstream());
    let headers = forwarded_headers(head, true);
    let request = apply_headers(
        inner
            .http
            .get(&url)
            .timeout(UPSTREAM_TIMEOUT)
            .header("Accept", "application/json"),
        &headers,
    );
    let response = request.send().await.map_err(|err| err.to_string())?;
    let status = response.status();
    let headers = filter_response_headers(response.headers());
    let bytes = response.bytes().await.map_err(|err| err.to_string())?;
    if !status.is_success() {
        return Ok(HttpReply {
            status,
            headers,
            body: bytes.to_vec(),
        });
    }

    let catalog: Value = serde_json::from_slice(&bytes).map_err(|err| err.to_string())?;
    let equipment = inner.equipment.lock().await.clone();
    let player = build_player_response(&catalog, &equipment);
    Ok(HttpReply::json(StatusCode::OK, &player))
}

fn build_player_response(catalog: &Value, equipment: &Equipment) -> Value {
    let mut cosmetics = Vec::new();
    let mut emotes = Vec::new();

    if let Some(groups) = catalog.get("cosmetics").and_then(Value::as_array) {
        for group in groups {
            let kind = group.get("type").and_then(Value::as_str).unwrap_or("");
            if kind.eq_ignore_ascii_case("emote") {
                let variant = group
                    .get("variants")
                    .and_then(Value::as_array)
                    .and_then(|variants| variants.first());
                emotes.push(json!({
                    "id": group.get("id").cloned().unwrap_or(Value::Null),
                    "name": group.get("name").cloned().unwrap_or_else(|| json!("")),
                    "url": variant.and_then(|v| v.get("url")).cloned().unwrap_or(Value::Null),
                    "hash": variant.and_then(|v| v.get("hash")).cloned().unwrap_or_else(|| json!("")),
                }));
            } else {
                cosmetics.push(group.clone());
            }
        }
    }

    let equipped: Map<String, Value> = equipment
        .iter()
        .map(|(slot, id)| (slot.clone(), json!(id)))
        .collect();

    json!({
        "cosmetics": cosmetics,
        "emotes": emotes,
        "equipped": equipped,
        "particle_color": Value::Null,
        "expiring": {},
    })
}

fn zero_price_item(item: &mut Value) {
    let Some(object) = item.as_object_mut() else {
        return;
    };
    object.insert("base_price".into(), json!(0.0));
    object.insert("sale".into(), Value::Null);
    if let Some(variants) = object.get_mut("variants").and_then(Value::as_array_mut) {
        for variant in variants {
            if let Some(variant) = variant.as_object_mut() {
                if variant.contains_key("base_price") || variant.contains_key("sale") {
                    variant.insert("base_price".into(), json!(0.0));
                    variant.insert("sale".into(), Value::Null);
                }
            }
        }
    }
}

fn rewrite_store_response(path: &str, value: &mut Value) -> bool {
    let path = path.trim_end_matches('/');
    if path == "/cosmetics/search" {
        if let Some(results) = value.get_mut("results").and_then(Value::as_array_mut) {
            for item in results {
                zero_price_item(item);
            }
            return true;
        }
        return false;
    }
    if path.starts_with("/cosmetics/view/") {
        zero_price_item(value);
        return true;
    }
    if path == "/bundles/search" {
        if let Some(bundles) = value.get_mut("bundles").and_then(Value::as_array_mut) {
            for bundle in bundles {
                zero_price_item(bundle);
            }
            return true;
        }
        return false;
    }
    if path.starts_with("/bundles/view/") {
        zero_price_item(value);
        if let Some(bundle) = value.get_mut("bundle") {
            zero_price_item(bundle);
        }
        return true;
    }
    false
}

fn should_rewrite_store(path: &str) -> bool {
    let path = path.trim_end_matches('/');
    path == "/cosmetics/search"
        || path.starts_with("/cosmetics/view/")
        || path == "/bundles/search"
        || path.starts_with("/bundles/view/")
}

async fn forward_http(
    inner: &ProxyInner,
    head: &RequestHead,
    method: &str,
    body: Vec<u8>,
) -> Result<HttpReply, String> {
    let upstream = inner.upstream();
    let target = head.origin_target();
    let url = format!("{upstream}{target}");
    let parsed_method = Method::from_bytes(method.as_bytes()).map_err(|err| err.to_string())?;
    let headers = forwarded_headers(head, false);

    let mut builder = inner
        .http
        .request(parsed_method.clone(), &url)
        .timeout(UPSTREAM_TIMEOUT);
    builder = apply_headers(builder, &headers);
    if !body.is_empty() || !matches!(parsed_method, Method::GET | Method::HEAD) {
        builder = builder.body(body);
    }

    let response = builder.send().await.map_err(|err| err.to_string())?;
    let status = response.status();
    let headers = filter_response_headers(response.headers());
    let bytes = response.bytes().await.map_err(|err| err.to_string())?;
    let mut body = bytes.to_vec();

    if method == "GET" && status.is_success() && should_rewrite_store(head.path()) {
        match serde_json::from_slice::<Value>(&body) {
            Ok(mut value) => {
                if rewrite_store_response(head.path(), &mut value)
                    && let Ok(rewritten) = serde_json::to_vec(&value)
                {
                    body = rewritten;
                }
            }
            Err(err) => {
                tracing::debug!(path = head.path(), %err, "[plus] store response was not JSON");
            }
        }
    }

    Ok(HttpReply {
        status,
        headers,
        body,
    })
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

async fn read_stream_head<S: AsyncRead + Unpin>(
    stream: &mut S,
    limit: usize,
) -> io::Result<(Vec<u8>, Vec<u8>)> {
    let mut buffer = Vec::new();
    let mut tmp = [0u8; 8192];
    loop {
        if let Some(position) = find_header_end(&buffer) {
            let end = position + 4;
            let head = buffer[..end].to_vec();
            let rest = buffer[end..].to_vec();
            return Ok((head, rest));
        }
        if buffer.len() > limit {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "upstream headers too large",
            ));
        }
        let read = stream.read(&mut tmp).await?;
        if read == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "upstream closed before sending headers",
            ));
        }
        buffer.extend_from_slice(&tmp[..read]);
    }
}

fn response_status_code(head: &[u8]) -> Option<u16> {
    let text = String::from_utf8_lossy(head);
    let first_line = text.lines().next()?;
    let mut parts = first_line.split_whitespace();
    let _version = parts.next()?;
    parts.next()?.parse().ok()
}

trait UpstreamIo: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> UpstreamIo for T {}

async fn handle_websocket(
    mut conn: Conn,
    inner: &ProxyInner,
    head: &RequestHead,
) -> io::Result<()> {
    let upstream = inner.upstream();
    let parsed = url::Url::parse(&upstream).map_err(|err| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("invalid upstream URL: {err}"),
        )
    })?;
    let secure = matches!(parsed.scheme(), "https" | "wss");
    if !secure && !matches!(parsed.scheme(), "http" | "ws") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unsupported upstream scheme",
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "upstream has no host"))?
        .to_string();
    let port = parsed
        .port_or_known_default()
        .unwrap_or(if secure { 443 } else { 80 });
    let host_header = match parsed.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.clone(),
    };

    let tcp = TcpStream::connect((host.as_str(), port)).await?;
    let _ = tcp.set_nodelay(true);
    let mut upstream_stream: Box<dyn UpstreamIo> = if secure {
        let server_name = tokio_rustls::rustls::pki_types::ServerName::try_from(host)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err.to_string()))?;
        Box::new(inner.tls.connect(server_name, tcp).await?)
    } else {
        Box::new(tcp)
    };

    let target = head.origin_target();
    let mut request = format!("GET {target} HTTP/1.1\r\nHost: {host_header}\r\n");
    let tokens = connection_tokens(&head.headers);
    for (key, value) in &head.headers {
        let lower = key.to_ascii_lowercase();
        if is_hop_by_hop(&lower)
            || matches!(
                lower.as_str(),
                "host" | "content-length" | "accept-encoding" | "expect"
            )
            || tokens.contains(&lower)
        {
            continue;
        }
        if key.contains(['\r', '\n']) || value.contains(['\r', '\n']) {
            continue;
        }
        request.push_str(key);
        request.push_str(": ");
        request.push_str(value);
        request.push_str("\r\n");
    }
    request.push_str("Connection: Upgrade\r\nUpgrade: websocket\r\n\r\n");

    upstream_stream.write_all(request.as_bytes()).await?;
    upstream_stream.flush().await?;

    let (upstream_head, upstream_leftover) =
        read_stream_head(&mut upstream_stream, MAX_HEADER_BYTES).await?;
    let code = response_status_code(&upstream_head).unwrap_or(502);

    if code == 101 {
        conn.stream.write_all(&upstream_head).await?;
        let client_leftover = conn.leftover();
        if !client_leftover.is_empty() {
            upstream_stream.write_all(&client_leftover).await?;
        }
        if !upstream_leftover.is_empty() {
            conn.stream.write_all(&upstream_leftover).await?;
        }
        conn.stream.flush().await?;
        upstream_stream.flush().await?;
        let _ = tokio::io::copy_bidirectional(&mut conn.stream, &mut upstream_stream).await;
        return Ok(());
    }

    conn.stream.write_all(&upstream_head).await?;
    if !upstream_leftover.is_empty() {
        conn.stream.write_all(&upstream_leftover).await?;
    }
    let _ = tokio::time::timeout(
        Duration::from_secs(3),
        tokio::io::copy(&mut upstream_stream, &mut conn.stream),
    )
    .await;
    conn.stream.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn player_response_owns_every_catalog_item_and_keeps_emotes_separate() {
        let catalog = json!({
            "cosmetics": [
                {
                    "id": 1,
                    "grouped": false,
                    "type": "cape",
                    "name": "Cape",
                    "allowed_slots": ["cape"],
                    "variants": [{"id": 10, "name": "Cape", "allowed_slots": ["cape"], "url": "u", "hash": "h"}]
                },
                {
                    "id": 2,
                    "grouped": false,
                    "type": "emote",
                    "name": "Wave",
                    "allowed_slots": [],
                    "variants": [{"id": 20, "name": "Wave", "url": "eu", "hash": "eh"}]
                }
            ]
        });
        let mut equipment = Equipment::new();
        equipment.insert("cape".into(), 10);
        let player = build_player_response(&catalog, &equipment);

        assert_eq!(player["cosmetics"].as_array().unwrap().len(), 1);
        assert_eq!(player["cosmetics"][0]["variants"][0]["id"], 10);
        assert_eq!(player["emotes"][0]["id"], 2);
        assert_eq!(player["emotes"][0]["url"], "eu");
        assert_eq!(player["emotes"][0]["hash"], "eh");
        assert_eq!(player["equipped"]["cape"], 10);
        assert_eq!(player["expiring"], json!({}));
        assert!(player["particle_color"].is_null());
    }

    #[test]
    fn store_prices_are_zeroed_for_search_view_and_bundles() {
        let mut search = json!({
            "results": [{"id": 1, "base_price": 4.99, "sale": {"price": 2.0, "percent": 60}}],
            "pagination": {}
        });
        assert!(rewrite_store_response("/cosmetics/search", &mut search));
        assert_eq!(search["results"][0]["base_price"], 0.0);
        assert!(search["results"][0]["sale"].is_null());

        let mut view = json!({"id": 1, "base_price": 9.99, "sale": {"price": 5.0, "percent": 50}});
        assert!(rewrite_store_response("/cosmetics/view/1", &mut view));
        assert_eq!(view["base_price"], 0.0);
        assert!(view["sale"].is_null());

        let mut bundles = json!({"bundles": [{"id": 7, "base_price": 19.99, "sale": null}]});
        assert!(rewrite_store_response("/bundles/search", &mut bundles));
        assert_eq!(bundles["bundles"][0]["base_price"], 0.0);

        let mut bundle = json!({"id": 7, "bundle": {"id": 7, "base_price": 19.99, "sale": {"price": 1.0}}});
        assert!(rewrite_store_response("/bundles/view/7", &mut bundle));
        assert_eq!(bundle["bundle"]["base_price"], 0.0);
        assert!(bundle["bundle"]["sale"].is_null());
    }

    #[test]
    fn equipment_update_merges_missing_slots_and_removes_nulls() {
        let mut equipment = Equipment::new();
        equipment.insert("cape".into(), 10);
        equipment.insert("hat".into(), 20);

        // Mirror the merge logic used by apply_equipment_update.
        let value = json!({"equipped": {"hat": null, "boots": 30}});
        let map = value["equipped"].as_object().unwrap();
        for (slot, value) in map {
            if value.is_null() {
                equipment.remove(slot);
            } else if let Some(id) = value.as_i64() {
                equipment.insert(slot.clone(), i32::try_from(id).unwrap());
            }
        }

        assert_eq!(equipment.get("cape"), Some(&10));
        assert_eq!(equipment.get("hat"), None);
        assert_eq!(equipment.get("boots"), Some(&30));
    }

    #[tokio::test]
    async fn proxy_forwards_rewrites_persists_and_intercepts_checkout() {
        let upstream = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let upstream_addr = upstream.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = upstream.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buffer = Vec::new();
                    let mut tmp = [0u8; 4096];
                    loop {
                        let read = stream.read(&mut tmp).await.unwrap_or(0);
                        if read == 0 {
                            return;
                        }
                        buffer.extend_from_slice(&tmp[..read]);
                        if find_header_end(&buffer).is_some() {
                            break;
                        }
                    }
                    let text = String::from_utf8_lossy(&buffer).to_string();
                    let first = text.lines().next().unwrap_or("").to_string();
                    let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let (status, body) = if path == "/cosmetics" {
                        (
                            "200 OK",
                            r#"{"cosmetics":[{"id":1,"grouped":false,"type":"cape","name":"Cape","allowed_slots":["cape"],"variants":[{"id":10,"name":"Cape","allowed_slots":["cape"],"url":"u","hash":"h"}]},{"id":2,"grouped":false,"type":"emote","name":"Wave","allowed_slots":[],"variants":[{"id":20,"name":"Wave","url":"eu","hash":"eh"}]}]}"#.to_string(),
                        )
                    } else if path.starts_with("/cosmetics/search") {
                        (
                            "200 OK",
                            r#"{"results":[{"id":1,"base_price":4.99,"sale":{"price":1.0,"percent":80}}]}"#.to_string(),
                        )
                    } else {
                        ("200 OK", r#"{"ok":true}"#.to_string())
                    };
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        });

        let state_path = std::env::temp_dir().join(format!(
            "zuchito-proxy-test-{}-{}.json",
            std::process::id(),
            rand::random::<u32>()
        ));
        let _ = std::fs::remove_file(&state_path);
        let inner = Arc::new(ProxyInner {
            upstream: RwLock::new(format!("http://{upstream_addr}")),
            state_path: state_path.clone(),
            equipment: Mutex::new(Equipment::new()),
            outfits: Mutex::new(OutfitEquipment::new()),
            http: build_http_client().unwrap(),
            tls: build_tls_connector(),
        });

        let send = |inner: Arc<ProxyInner>, request: String| async move {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                if let Ok((stream, _)) = listener.accept().await {
                    let _ = handle_connection(stream, inner).await;
                }
            });
            let mut client = TcpStream::connect(addr).await.unwrap();
            client.write_all(request.as_bytes()).await.unwrap();
            let mut response = Vec::new();
            client.read_to_end(&mut response).await.unwrap();
            String::from_utf8_lossy(&response).into_owned()
        };

        let player = send(
            Arc::clone(&inner),
            "GET /cosmetics/player HTTP/1.1\r\nHost: localhost\r\nAccept: application/json\r\n\r\n".into(),
        )
        .await;
        assert!(player.starts_with("HTTP/1.1 200"));
        assert!(player.contains(r#""id":10"#));
        assert!(player.contains(r#""id":2"#));
        assert!(player.contains(r#""emotes""#));

        let put_body = r#"{"equipped":{"cape":10,"hat":null}}"#;
        let put = send(
            Arc::clone(&inner),
            format!(
                "PUT /cosmetics/player HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{put_body}",
                put_body.len()
            ),
        )
        .await;
        assert!(put.starts_with("HTTP/1.1 204"), "{put}");

        let player = send(
            Arc::clone(&inner),
            "GET /cosmetics/player HTTP/1.1\r\nHost: localhost\r\n\r\n".into(),
        )
        .await;
        assert!(player.contains(r#""equipped":{"cape":10}"#), "{player}");
        let saved = std::fs::read_to_string(&state_path).unwrap();
        assert!(saved.contains("\"cape\": 10"));

        let search = send(
            Arc::clone(&inner),
            "GET /cosmetics/search?page=1 HTTP/1.1\r\nHost: localhost\r\n\r\n".into(),
        )
        .await;
        assert!(search.contains(r#""base_price":0.0"#), "{search}");
        assert!(search.contains(r#""sale":null"#), "{search}");

        let checkout = send(
            Arc::clone(&inner),
            "POST /v1/checkout/create HTTP/1.1\r\nHost: localhost\r\nContent-Length: 2\r\n\r\n{}".into(),
        )
        .await;
        assert!(checkout.starts_with("HTTP/1.1 200"));
        assert!(checkout.contains(r#""completed":true"#));

        let _ = std::fs::remove_file(&state_path);
    }

    #[tokio::test]
    async fn outfit_calls_sync_the_local_equipped_look() {
        let upstream = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let upstream_addr = upstream.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut stream, _)) = upstream.accept().await else {
                    break;
                };
                tokio::spawn(async move {
                    let mut buffer = Vec::new();
                    let mut tmp = [0u8; 4096];
                    loop {
                        let read = stream.read(&mut tmp).await.unwrap_or(0);
                        if read == 0 {
                            return;
                        }
                        buffer.extend_from_slice(&tmp[..read]);
                        if find_header_end(&buffer).is_some() {
                            break;
                        }
                    }
                    let text = String::from_utf8_lossy(&buffer).to_string();
                    let first = text.lines().next().unwrap_or("").to_string();
                    let mut parts = first.split_whitespace();
                    let method = parts.next().unwrap_or("").to_string();
                    let path = parts.next().unwrap_or("/").to_string();
                    let (status, body): (&str, &str) = match (method.as_str(), path.as_str()) {
                        ("GET", "/outfits") => (
                            "200 OK",
                            r#"{"outfits":[{"id":5,"name":"Old","equipped":{"cape":99}},{"id":7,"name":"New","equipped":{"cape":99}}],"active_outfit_id":5,"limit":10}"#,
                        ),
                        ("POST", "/outfits") => (
                            "200 OK",
                            r#"{"id":7,"name":"New","equipped":{"cape":99},"created_at":"","updated_at":""}"#,
                        ),
                        ("POST", "/outfits/5/apply") => (
                            "200 OK",
                            r#"{"outfit":{"id":5,"name":"Old","equipped":{"cape":99,"hat":77}},"skin":null,"adopted":false}"#,
                        ),
                        ("DELETE", "/outfits/7") => ("204 No Content", ""),
                        _ => ("200 OK", r#"{"ok":true}"#),
                    };
                    let response = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(response.as_bytes()).await;
                    let _ = stream.shutdown().await;
                });
            }
        });

        let state_path = std::env::temp_dir().join(format!(
            "zuchito-proxy-outfit-test-{}-{}.json",
            std::process::id(),
            rand::random::<u32>()
        ));
        let _ = std::fs::remove_file(&state_path);
        let inner = Arc::new(ProxyInner {
            upstream: RwLock::new(format!("http://{upstream_addr}")),
            state_path: state_path.clone(),
            equipment: Mutex::new(Equipment::new()),
            outfits: Mutex::new(OutfitEquipment::new()),
            http: build_http_client().unwrap(),
            tls: build_tls_connector(),
        });

        let send = |inner: Arc<ProxyInner>, request: String| async move {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(async move {
                if let Ok((stream, _)) = listener.accept().await {
                    let _ = handle_connection(stream, inner).await;
                }
            });
            let mut client = TcpStream::connect(addr).await.unwrap();
            client.write_all(request.as_bytes()).await.unwrap();
            let mut response = Vec::new();
            client.read_to_end(&mut response).await.unwrap();
            String::from_utf8_lossy(&response).into_owned()
        };

        let put_body = r#"{"equipped":{"hat":20}}"#;
        let put = send(
            Arc::clone(&inner),
            format!(
                "PUT /cosmetics/player HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{put_body}",
                put_body.len()
            ),
        )
        .await;
        assert!(put.starts_with("HTTP/1.1 204"), "{put}");

        // Creating an outfit snapshots the current local look.
        let created = send(
            Arc::clone(&inner),
            "POST /outfits HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{}".into(),
        )
        .await;
        assert!(created.starts_with("HTTP/1.1 200"), "{created}");
        assert!(created.contains(r#""equipped":{"hat":20}"#), "{created}");

        // Listing outfits serves the local snapshot for created outfits and
        // leaves upstream outfits without a snapshot untouched.
        let listed = send(
            Arc::clone(&inner),
            "GET /outfits HTTP/1.1\r\nHost: localhost\r\n\r\n".into(),
        )
        .await;
        let list: Value =
            serde_json::from_str(listed.split_once("\r\n\r\n").unwrap().1).unwrap();
        let outfits = list["outfits"].as_array().unwrap();
        let old = outfits.iter().find(|outfit| outfit["id"] == 5).unwrap();
        let new = outfits.iter().find(|outfit| outfit["id"] == 7).unwrap();
        assert_eq!(old["equipped"], json!({"cape": 99}), "{listed}");
        assert_eq!(new["equipped"], json!({"hat": 20}), "{listed}");

        // Applying an upstream outfit replaces the local look.
        let applied = send(
            Arc::clone(&inner),
            "POST /outfits/5/apply HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n\r\n".into(),
        )
        .await;
        assert!(applied.starts_with("HTTP/1.1 200"), "{applied}");
        assert!(applied.contains(r#""equipped":{"cape":99,"hat":77}"#), "{applied}");

        let player = send(
            Arc::clone(&inner),
            "GET /cosmetics/player HTTP/1.1\r\nHost: localhost\r\n\r\n".into(),
        )
        .await;
        // The mock upstream 404s the catalog here, so inspect the saved state.
        let _ = player;
        let saved = std::fs::read_to_string(&state_path).unwrap();
        assert!(saved.contains("\"cape\": 99"), "{saved}");
        assert!(saved.contains("\"hat\": 77"), "{saved}");
        assert!(saved.contains("\"7\""), "{saved}");

        // Deleting an outfit forgets its snapshot.
        let deleted = send(
            Arc::clone(&inner),
            "DELETE /outfits/7 HTTP/1.1\r\nHost: localhost\r\n\r\n".into(),
        )
        .await;
        assert!(deleted.starts_with("HTTP/1.1 204"), "{deleted}");
        let listed = send(
            Arc::clone(&inner),
            "GET /outfits HTTP/1.1\r\nHost: localhost\r\n\r\n".into(),
        )
        .await;
        let list: Value =
            serde_json::from_str(listed.split_once("\r\n\r\n").unwrap().1).unwrap();
        let new = list["outfits"]
            .as_array()
            .unwrap()
            .iter()
            .find(|outfit| outfit["id"] == 7)
            .unwrap();
        assert_eq!(new["equipped"], json!({"cape": 99}), "{listed}");

        let _ = std::fs::remove_file(&state_path);
    }

    #[tokio::test]
    async fn websocket_upgrade_and_bytes_are_relayed() {
        let upstream = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let upstream_addr = upstream.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut stream, _) = upstream.accept().await.unwrap();
            let mut buffer = Vec::new();
            let mut tmp = [0u8; 4096];
            loop {
                let read = stream.read(&mut tmp).await.unwrap();
                assert!(read > 0);
                buffer.extend_from_slice(&tmp[..read]);
                if find_header_end(&buffer).is_some() {
                    break;
                }
            }
            let text = String::from_utf8_lossy(&buffer);
            let key = text
                .lines()
                .find_map(|line| line.strip_prefix("Sec-WebSocket-Key: "))
                .unwrap()
                .trim()
                .to_string();
            use base64::Engine as _;
            use sha1::{Digest, Sha1};
            let mut hasher = Sha1::new();
            hasher.update(key.as_bytes());
            hasher.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
            let accept = base64::engine::general_purpose::STANDARD.encode(hasher.finalize());
            let response = format!(
                "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
            );
            stream.write_all(response.as_bytes()).await.unwrap();
            let mut payload = [0u8; 4];
            stream.read_exact(&mut payload).await.unwrap();
            stream.write_all(&payload).await.unwrap();
        });

        let proxy_inner = Arc::new(ProxyInner {
            upstream: RwLock::new(format!("http://{upstream_addr}")),
            state_path: std::env::temp_dir().join("zuchito-ws-test.json"),
            equipment: Mutex::new(Equipment::new()),
            outfits: Mutex::new(OutfitEquipment::new()),
            http: build_http_client().unwrap(),
            tls: build_tls_connector(),
        });
        let front = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let front_addr = front.local_addr().unwrap();
        tokio::spawn(async move {
            let (stream, _) = front.accept().await.unwrap();
            let _ = handle_connection(stream, proxy_inner).await;
        });

        let mut client = TcpStream::connect(front_addr).await.unwrap();
        let key = "dGhlIHNhbXBsZSBub25jZQ==";
        let request = format!(
            "GET /websocket HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\nAuthorization: Bearer test\r\n\r\n"
        );
        client.write_all(request.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        let mut tmp = [0u8; 1];
        while find_header_end(&head).is_none() {
            client.read_exact(&mut tmp).await.unwrap();
            head.push(tmp[0]);
        }
        let head_text = String::from_utf8_lossy(&head);
        assert!(head_text.starts_with("HTTP/1.1 101"), "{head_text}");
        assert!(head_text.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo="), "{head_text}");
        client.write_all(b"ping").await.unwrap();
        let mut echoed = [0u8; 4];
        client.read_exact(&mut echoed).await.unwrap();
        assert_eq!(&echoed, b"ping");
    }
}
