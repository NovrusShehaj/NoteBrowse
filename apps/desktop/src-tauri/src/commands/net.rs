//! The provider network gateway.
//!
//! This is the only place in NoteBrowse that makes an outbound request on the
//! agent's behalf, and the only place a provider key is ever read. The webview
//! has no HTTP plugin, and the application CSP keeps `connect-src` closed to
//! the internet, so a request reaching a model provider must come through here.
//!
//! What the caller supplies and what it does *not* control:
//!
//! | Caller supplies | Gateway decides |
//! |---|---|
//! | provider id | whether that provider is configured |
//! | url | that its host equals the provider's pinned host |
//! | headers | which header names are permitted, and the credential value |
//! | body | nothing — except that it may not contain a secret placeholder |
//!
//! A credential is written as `{{secret:<providerId>}}` in a header value. The
//! substitution happens here, milliseconds before the bytes leave the process,
//! and the resolved value is never returned, logged, or echoed. If the request
//! fails, the error names the status and the host — never a header.
//!
//! Redirects are refused outright. A 302 is the classic way to walk an
//! `Authorization` header off its intended host, and following one would defeat
//! the pinning above.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use tauri::ipc::Channel;
use tauri::State;

use crate::error::{CommandError, CommandResult};
use crate::providers::{self, Provider};
use crate::state::AppState;

/// The largest request body an adapter may send. Generous for a long
/// conversation, small enough that a runaway loop is not an upload.
const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

/// The largest response we will stream before giving up. A provider that keeps
/// talking past this is malfunctioning.
const MAX_RESPONSE_BYTES: usize = 32 * 1024 * 1024;

/// The header names an adapter may set.
///
/// An allowlist rather than a denylist: NoteBrowse ships the adapters, so the
/// full set of headers they need is known, and anything outside it is a bug or
/// an attempt to smuggle something (a `Cookie`, an overridden `Host`) past the
/// pinning above.
const ALLOWED_HEADERS: &[&str] = &[
    "accept",
    "anthropic-beta",
    "anthropic-version",
    "authorization",
    "content-type",
    "http-referer",
    "openai-beta",
    "openai-organization",
    "openai-project",
    "x-api-key",
    "x-title",
];

/// What the webview asks for.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct NetRequest {
    pub provider_id: String,
    pub url: String,
    /// Only `POST` is accepted; the field exists so the refusal is explicit.
    pub method: String,
    pub headers: HashMap<String, String>,
    pub body: String,
}

/// One piece of the response, delivered over a Tauri Channel.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct NetChunk {
    /// Decoded body text. Empty on the terminal chunk.
    pub text: String,
    /// Set once, on the first chunk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
    /// Set on the terminal chunk when the request failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub done: bool,
}

impl NetChunk {
    fn text(text: String) -> Self {
        Self {
            text,
            status: None,
            error: None,
            done: false,
        }
    }
    fn opened(status: u16) -> Self {
        Self {
            text: String::new(),
            status: Some(status),
            error: None,
            done: false,
        }
    }
    fn finished() -> Self {
        Self {
            text: String::new(),
            status: None,
            error: None,
            done: true,
        }
    }
    fn failed(error: impl Into<String>) -> Self {
        Self {
            text: String::new(),
            status: None,
            error: Some(error.into()),
            done: true,
        }
    }
}

/// In-flight requests, so `net_cancel` can stop one.
#[derive(Default)]
pub struct NetRegistry {
    inner: Mutex<HashMap<String, Arc<tokio::sync::Notify>>>,
}

impl NetRegistry {
    fn begin(&self, id: &str) -> Arc<tokio::sync::Notify> {
        let token = Arc::new(tokio::sync::Notify::new());
        self.inner
            .lock()
            .expect("net registry poisoned")
            .insert(id.to_string(), token.clone());
        token
    }

    fn end(&self, id: &str) {
        self.inner.lock().expect("net registry poisoned").remove(id);
    }

    pub fn cancel(&self, id: &str) -> bool {
        match self.inner.lock().expect("net registry poisoned").remove(id) {
            Some(token) => {
                token.notify_waiters();
                true
            }
            None => false,
        }
    }
}

/// A request that has passed every check, with credentials already substituted.
///
/// Deliberately not `Debug` or `Serialize`: after `prepare`, one of these
/// header values is a live API key, and the type should not make it easy to
/// print. It exists only long enough to be handed to the HTTP client.
pub struct Prepared {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: String,
}

/// Validate a request and resolve its credential.
///
/// Split out from the command so the rules can be tested without a Tauri
/// runtime, a keychain, or a network. `secret` is called at most once, and only
/// for the request's own provider.
pub fn prepare<F>(
    providers_list: &[Provider],
    request: &NetRequest,
    mut secret: F,
) -> CommandResult<Prepared>
where
    F: FnMut(&str) -> CommandResult<String>,
{
    let provider = providers_list
        .iter()
        .find(|p| p.id == request.provider_id)
        .ok_or_else(|| CommandError::new("unknown_provider", "That provider is not configured."))?;

    if !request.method.eq_ignore_ascii_case("POST") {
        return Err(CommandError::new(
            "bad_method",
            "The provider gateway only sends POST requests.",
        ));
    }

    if !providers::is_acceptable_url(&request.url) {
        return Err(CommandError::new(
            "bad_url",
            "Provider requests must use https.",
        ));
    }

    // The pinned host. Set when the provider was configured, and nothing at
    // request time can widen it — including a `Host` header, which is not on
    // the allowlist below.
    let expected = providers::allowed_host(provider)?;
    let actual = providers::url_host(&request.url)
        .ok_or_else(|| CommandError::new("bad_url", "That URL has no host."))?;
    if actual != expected {
        return Err(CommandError::new(
            "host_not_allowed",
            format!("{} may only be contacted at {expected}.", provider.label),
        ));
    }

    if request.body.len() > MAX_BODY_BYTES {
        return Err(CommandError::new(
            "body_too_large",
            "That request is too large to send.",
        ));
    }

    // A placeholder in the body would put a key somewhere it can be echoed back
    // by the provider, logged by a proxy, or stored in a conversation record.
    // Credentials go in headers, and only in headers.
    if contains_placeholder(&request.body) {
        return Err(CommandError::new(
            "secret_in_body",
            "A credential placeholder may only appear in a request header.",
        ));
    }

    let mut headers = Vec::with_capacity(request.headers.len());
    let mut resolved: Option<String> = None;
    for (name, value) in &request.headers {
        let lower = name.to_ascii_lowercase();
        if !ALLOWED_HEADERS.contains(&lower.as_str()) {
            return Err(CommandError::new(
                "header_not_allowed",
                format!("The provider gateway does not send a {name} header."),
            ));
        }
        // Header injection: a newline in a value would let one header become
        // several. reqwest rejects these too, but the error should say why.
        if value.contains(['\r', '\n']) || name.contains(['\r', '\n']) {
            return Err(CommandError::new(
                "bad_header",
                "A header may not contain a line break.",
            ));
        }

        let value = match placeholder_provider(value) {
            None => value.clone(),
            Some(id) if id == request.provider_id => {
                let key = match &resolved {
                    Some(existing) => existing.clone(),
                    None => {
                        let key = secret(&request.provider_id)?;
                        resolved = Some(key.clone());
                        key
                    }
                };
                substitute(value, &request.provider_id, &key)
            }
            // Naming another provider would let one provider's request carry a
            // different provider's key. Refused rather than ignored.
            Some(other) => {
                return Err(CommandError::new(
                    "wrong_secret",
                    format!(
                        "A request to {} may not use {other}'s credential.",
                        provider.id
                    ),
                ));
            }
        };
        headers.push((lower, value));
    }

    Ok(Prepared {
        url: request.url.clone(),
        headers,
        body: request.body.clone(),
    })
}

/// The provider id named by the first `{{secret:…}}` placeholder in a value.
fn placeholder_provider(value: &str) -> Option<&str> {
    let start = value.find("{{secret:")? + "{{secret:".len();
    let rest = &value[start..];
    let end = rest.find("}}")?;
    Some(&rest[..end])
}

fn contains_placeholder(value: &str) -> bool {
    placeholder_provider(value).is_some()
}

fn substitute(value: &str, provider_id: &str, key: &str) -> String {
    value.replace(&format!("{{{{secret:{provider_id}}}}}"), key)
}

/// Read a provider key out of the keychain.
///
/// The only caller is [`prepare`], and the value it returns lives in a header
/// until the request is sent.
fn keychain_secret(provider_id: &str) -> CommandResult<String> {
    match super::secrets::entry_for(provider_id)?.get_password() {
        Ok(key) => Ok(key),
        Err(keyring::Error::NoEntry) => Err(CommandError::new(
            "no_key",
            "Add an API key for this provider in Settings → AI.",
        )),
        Err(e) => Err(CommandError::new("keychain", e.to_string())),
    }
}

/// A probe deliberately returns no provider-controlled body, headers, or URL.
#[derive(Debug, Clone, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct NetProbeResult {
    pub ok: bool,
    pub status: u16,
    pub code: String,
    pub message: String,
}

fn probe_status(status: u16) -> NetProbeResult {
    let (code, message) = match status {
        200..=299 => ("ok", "Connection succeeded.".to_string()),
        401 | 403 => ("auth", "The provider rejected the API key.".into()),
        429 => (
            "rate_limit",
            "The provider is rate limiting this key.".into(),
        ),
        500..=599 => (
            "overloaded",
            "The provider is having trouble right now.".into(),
        ),
        300..=399 => (
            "redirect",
            "The provider redirected the request, which NoteBrowse does not follow.".into(),
        ),
        _ => (
            "invalid_request",
            format!("The provider refused the request ({status})."),
        ),
    };
    NetProbeResult {
        ok: code == "ok",
        status,
        code: code.into(),
        message,
    }
}

async fn probe_response(prepared: Prepared) -> CommandResult<NetProbeResult> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| CommandError::new("network", describe_transport_error(e)))?;
    let mut builder = client.post(&prepared.url).body(prepared.body);
    for (name, value) in prepared.headers {
        builder = builder.header(name, value);
    }
    match builder.send().await {
        Ok(response) => Ok(probe_status(response.status().as_u16())),
        Err(error) => Ok(NetProbeResult {
            ok: false,
            status: 0,
            code: "network".into(),
            message: describe_transport_error(error),
        }),
    }
}

#[tauri::command]
pub async fn net_probe(
    state: State<'_, AppState>,
    request: NetRequest,
) -> CommandResult<NetProbeResult> {
    let prepared = prepare(&providers::load(&state.paths), &request, keychain_secret)?;
    probe_response(prepared).await
}

/// Send one request and stream the response back over `channel`.
///
/// Returns when the stream ends. Cancellation is out-of-band, via
/// [`net_cancel`] with the same `request_id`.
#[tauri::command]
pub async fn net_request_stream(
    state: State<'_, AppState>,
    request_id: String,
    request: NetRequest,
    channel: Channel<NetChunk>,
) -> CommandResult<()> {
    let providers_list = providers::load(&state.paths);
    let prepared = prepare(&providers_list, &request, keychain_secret)?;

    // Logged without the URL's path or query: some providers accept a key as a
    // query parameter, and this line goes to a file on disk.
    let host = providers::url_host(&prepared.url).unwrap_or_default();
    tracing::info!(provider = %request.provider_id, %host, "provider request");

    let client = reqwest::Client::builder()
        // See the module docs: following a redirect would move a live
        // credential to a host that was never pinned.
        .redirect(reqwest::redirect::Policy::none())
        .timeout(std::time::Duration::from_secs(600))
        .connect_timeout(std::time::Duration::from_secs(30))
        .user_agent(concat!("NoteBrowse/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|e| CommandError::new("network", e.to_string()))?;

    let mut builder = client.post(&prepared.url).body(prepared.body);
    for (name, value) in prepared.headers {
        builder = builder.header(name, value);
    }

    let cancel = state.net.begin(&request_id);
    let outcome = stream_response(builder, &channel, &cancel).await;
    state.net.end(&request_id);

    match outcome {
        Ok(()) => {
            let _ = channel.send(NetChunk::finished());
            Ok(())
        }
        Err(message) => {
            // Delivered on the channel rather than as a command rejection so
            // the adapter sees a terminal event either way.
            let _ = channel.send(NetChunk::failed(message));
            Ok(())
        }
    }
}

async fn stream_response(
    builder: reqwest::RequestBuilder,
    channel: &Channel<NetChunk>,
    cancel: &tokio::sync::Notify,
) -> Result<(), String> {
    let response = tokio::select! {
        biased;
        () = cancel.notified() => return Err("cancelled".into()),
        result = builder.send() => result.map_err(describe_transport_error)?,
    };

    let status = response.status();
    let _ = channel.send(NetChunk::opened(status.as_u16()));

    let mut stream = response.bytes_stream();
    let mut total = 0usize;
    // SSE frames are ASCII-delimited but data is UTF-8, and a chunk boundary
    // can fall inside a multi-byte character. Carry the incomplete tail.
    let mut pending: Vec<u8> = Vec::new();

    loop {
        let next = tokio::select! {
            biased;
            () = cancel.notified() => return Err("cancelled".into()),
            next = stream.next() => next,
        };
        let Some(chunk) = next else { break };
        let bytes = chunk.map_err(describe_transport_error)?;

        total += bytes.len();
        if total > MAX_RESPONSE_BYTES {
            return Err("The provider sent more data than NoteBrowse will read.".into());
        }

        pending.extend_from_slice(&bytes);
        let text = match std::str::from_utf8(&pending) {
            Ok(text) => {
                let owned = text.to_string();
                pending.clear();
                owned
            }
            Err(e) => {
                let good = e.valid_up_to();
                let owned = String::from_utf8_lossy(&pending[..good]).into_owned();
                pending.drain(..good);
                owned
            }
        };
        if !text.is_empty() {
            let _ = channel.send(NetChunk::text(text));
        }
    }

    if !pending.is_empty() {
        let _ = channel.send(NetChunk::text(
            String::from_utf8_lossy(&pending).into_owned(),
        ));
    }
    Ok(())
}

/// Turn a transport failure into something safe to show.
///
/// `reqwest`'s `Display` includes the URL, which is fine, but not the headers.
/// The message is kept short and never interpolates anything from `Prepared`.
fn describe_transport_error(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "The provider did not respond in time.".into()
    } else if error.is_connect() {
        "Could not reach the provider.".into()
    } else if error.is_redirect() {
        "The provider redirected the request, which NoteBrowse does not follow.".into()
    } else {
        "The provider request failed.".into()
    }
}

/// Stop an in-flight request. Safe to call for an id that already finished.
#[tauri::command]
pub fn net_cancel(state: State<'_, AppState>, request_id: String) -> bool {
    state.net.cancel(&request_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::ProviderKind;

    #[tokio::test]
    async fn probe_drops_body_headers_and_does_not_follow_redirects() {
        use std::io::{Read, Write};
        for status in [200, 401, 403, 302] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let address = listener.local_addr().unwrap();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut input = [0; 4096];
                let _ = stream.read(&mut input).unwrap();
                write!(stream, "HTTP/1.1 {status} Test\r\nContent-Length: 14\r\nX-Secret: hidden-header\r\nLocation: http://127.0.0.1:1/leak\r\nConnection: close\r\n\r\nhidden-content").unwrap();
            });
            let result = probe_response(Prepared {
                url: format!("http://{address}/"),
                headers: vec![("authorization".into(), "private-test-value".into())],
                body: "{}".into(),
            })
            .await
            .unwrap();
            server.join().unwrap();
            assert_eq!(result.status, status);
            assert_eq!(result.ok, status == 200);
            let json = serde_json::to_string(&result).unwrap();
            for forbidden in [
                "hidden-content",
                "hidden-header",
                "private-test-value",
                "authorization",
                "Location",
            ] {
                assert!(!json.contains(forbidden));
            }
            if status == 401 || status == 403 {
                assert_eq!(result.code, "auth");
            }
        }
    }

    #[tokio::test]
    async fn probe_transport_errors_are_safe() {
        let result = probe_response(Prepared {
            url: "http://127.0.0.1:1/?sensitive-query".into(),
            headers: vec![],
            body: String::new(),
        })
        .await
        .unwrap();
        assert!(!result.ok);
        assert_eq!(result.code, "network");
        assert!(!result.message.contains("sensitive-query"));
    }

    fn anthropic() -> Provider {
        Provider {
            id: "anthropic".into(),
            label: "Anthropic".into(),
            kind: ProviderKind::Anthropic,
            base_url: "https://api.anthropic.com".into(),
            model: "claude-sonnet-5".into(),
            has_key: true,
            key_hint: None,
        }
    }

    fn openai() -> Provider {
        Provider {
            id: "openai".into(),
            label: "OpenAI".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: "https://api.openai.com".into(),
            model: "gpt-5".into(),
            has_key: true,
            key_hint: None,
        }
    }

    fn request(url: &str, headers: &[(&str, &str)]) -> NetRequest {
        NetRequest {
            provider_id: "anthropic".into(),
            url: url.into(),
            method: "POST".into(),
            headers: headers
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            body: "{}".into(),
        }
    }

    /// A secret source that records every id it was asked for, so a test can
    /// assert the keychain was not touched on a rejected request.
    struct Recorder(std::cell::RefCell<Vec<String>>);
    impl Recorder {
        fn new() -> Self {
            Self(std::cell::RefCell::new(Vec::new()))
        }
        fn f(&self) -> impl FnMut(&str) -> CommandResult<String> + '_ {
            move |id: &str| {
                self.0.borrow_mut().push(id.to_string());
                Ok(format!("KEY-FOR-{id}"))
            }
        }
        fn asked(&self) -> Vec<String> {
            self.0.borrow().clone()
        }
    }

    /// `expect_err` needs `Debug` on the success type, and [`Prepared`]
    /// deliberately has none: after a successful `prepare` one of its header
    /// values is a live credential, and nothing should make it printable.
    fn refusal(result: CommandResult<Prepared>, what: &str) -> CommandError {
        match result {
            Err(error) => error,
            Ok(_) => panic!("{what} was allowed but must be refused"),
        }
    }

    #[test]
    fn a_valid_request_gets_its_credential_substituted() {
        let recorder = Recorder::new();
        let prepared = prepare(
            &[anthropic()],
            &request(
                "https://api.anthropic.com/v1/messages",
                &[
                    ("x-api-key", "{{secret:anthropic}}"),
                    ("content-type", "application/json"),
                ],
            ),
            recorder.f(),
        )
        .expect("should be allowed");

        let key = prepared
            .headers
            .iter()
            .find(|(n, _)| n == "x-api-key")
            .map(|(_, v)| v.as_str());
        assert_eq!(key, Some("KEY-FOR-anthropic"));
        assert_eq!(recorder.asked(), vec!["anthropic"]);
        // Header names are normalised so the allowlist check cannot be dodged
        // by casing.
        assert!(prepared
            .headers
            .iter()
            .all(|(n, _)| n.chars().all(|c| !c.is_ascii_uppercase())));
    }

    #[test]
    fn header_names_are_matched_case_insensitively() {
        let recorder = Recorder::new();
        let prepared = prepare(
            &[anthropic()],
            &request(
                "https://api.anthropic.com/v1/messages",
                &[("X-Api-Key", "{{secret:anthropic}}")],
            ),
            recorder.f(),
        )
        .expect("casing is not a bypass, nor a rejection");
        assert_eq!(prepared.headers[0].0, "x-api-key");
    }

    #[test]
    fn a_request_to_another_host_is_refused() {
        let recorder = Recorder::new();
        let error = refusal(
            prepare(
                &[anthropic()],
                &request(
                    "https://evil.example.com/v1/messages",
                    &[("x-api-key", "{{secret:anthropic}}")],
                ),
                recorder.f(),
            ),
            "a different host must not be reachable",
        );
        assert_eq!(error.code, "host_not_allowed");
        // The important half: the key was never read, so a rejected request
        // cannot leave a credential anywhere.
        assert!(recorder.asked().is_empty());
    }

    #[test]
    fn a_userinfo_prefix_cannot_disguise_the_host() {
        let recorder = Recorder::new();
        // `https://api.anthropic.com@evil.example.com/` is a request to
        // evil.example.com by every URL parser, and must be read that way here.
        let error = refusal(
            prepare(
                &[anthropic()],
                &request(
                    "https://api.anthropic.com@evil.example.com/v1/messages",
                    &[("x-api-key", "{{secret:anthropic}}")],
                ),
                recorder.f(),
            ),
            "userinfo must not be mistaken for the host",
        );
        assert_eq!(error.code, "host_not_allowed");
        assert!(recorder.asked().is_empty());
    }

    #[test]
    fn a_subdomain_of_the_pinned_host_is_still_a_different_host() {
        let recorder = Recorder::new();
        let error = refusal(
            prepare(
                &[anthropic()],
                &request(
                    "https://api.anthropic.com.evil.example.com/v1/messages",
                    &[("x-api-key", "{{secret:anthropic}}")],
                ),
                recorder.f(),
            ),
            "suffix matching would be a hole",
        );
        assert_eq!(error.code, "host_not_allowed");
        assert!(recorder.asked().is_empty());
    }

    #[test]
    fn plain_http_is_refused() {
        let recorder = Recorder::new();
        let error = refusal(
            prepare(
                &[anthropic()],
                &request("http://api.anthropic.com/v1/messages", &[]),
                recorder.f(),
            ),
            "a credential must not travel in clear text",
        );
        assert_eq!(error.code, "bad_url");
        assert!(recorder.asked().is_empty());
    }

    #[test]
    fn an_unconfigured_provider_is_refused() {
        let recorder = Recorder::new();
        let error = refusal(
            prepare(
                &[openai()],
                &request("https://api.anthropic.com/v1/messages", &[]),
                recorder.f(),
            ),
            "the agent picks among configured providers, it does not invent them",
        );
        assert_eq!(error.code, "unknown_provider");
    }

    #[test]
    fn only_post_is_sent() {
        let recorder = Recorder::new();
        let mut req = request("https://api.anthropic.com/v1/messages", &[]);
        req.method = "GET".into();
        let error = refusal(prepare(&[anthropic()], &req, recorder.f()), "only POST");
        assert_eq!(error.code, "bad_method");
    }

    #[test]
    fn a_header_outside_the_allowlist_is_refused() {
        let recorder = Recorder::new();
        for name in [
            "cookie",
            "host",
            "x-forwarded-for",
            "origin",
            "referer",
            "x-goog-api-key",
        ] {
            let error = refusal(
                prepare(
                    &[anthropic()],
                    &request(
                        "https://api.anthropic.com/v1/messages",
                        &[(name, "anything")],
                    ),
                    recorder.f(),
                ),
                name,
            );
            assert_eq!(error.code, "header_not_allowed", "{name}");
        }
        assert!(recorder.asked().is_empty());
    }

    #[test]
    fn openrouter_attribution_headers_are_allowed() {
        let recorder = Recorder::new();
        prepare(
            &[anthropic()],
            &request(
                "https://api.anthropic.com/v1/messages",
                &[
                    ("x-api-key", "{{secret:anthropic}}"),
                    ("http-referer", "https://example.com"),
                    ("x-title", "NoteBrowse"),
                ],
            ),
            recorder.f(),
        )
        .expect("OpenRouter attribution headers are on the allowlist");
    }

    #[test]
    fn another_providers_credential_cannot_be_borrowed() {
        let recorder = Recorder::new();
        let error = refusal(
            prepare(
                &[anthropic(), openai()],
                &request(
                    "https://api.anthropic.com/v1/messages",
                    &[("x-api-key", "{{secret:openai}}")],
                ),
                recorder.f(),
            ),
            "one provider must not carry another's key",
        );
        assert_eq!(error.code, "wrong_secret");
        assert!(recorder.asked().is_empty());
    }

    #[test]
    fn a_placeholder_in_the_body_is_refused() {
        let recorder = Recorder::new();
        let mut req = request("https://api.anthropic.com/v1/messages", &[]);
        req.body = r#"{"note":"{{secret:anthropic}}"}"#.into();
        let error = refusal(
            prepare(&[anthropic()], &req, recorder.f()),
            "keys belong in headers only",
        );
        assert_eq!(error.code, "secret_in_body");
        assert!(recorder.asked().is_empty());
    }

    #[test]
    fn a_line_break_in_a_header_is_refused() {
        let recorder = Recorder::new();
        let error = refusal(
            prepare(
                &[anthropic()],
                &request(
                    "https://api.anthropic.com/v1/messages",
                    &[("authorization", "Bearer x\r\nX-Injected: 1")],
                ),
                recorder.f(),
            ),
            "header injection",
        );
        assert_eq!(error.code, "bad_header");
    }

    #[test]
    fn an_oversized_body_is_refused_before_the_keychain_is_touched() {
        let recorder = Recorder::new();
        let mut req = request(
            "https://api.anthropic.com/v1/messages",
            &[("x-api-key", "{{secret:anthropic}}")],
        );
        req.body = "x".repeat(MAX_BODY_BYTES + 1);
        let error = refusal(prepare(&[anthropic()], &req, recorder.f()), "too large");
        assert_eq!(error.code, "body_too_large");
        assert!(recorder.asked().is_empty());
    }

    #[test]
    fn the_key_is_read_once_even_with_several_credential_headers() {
        let recorder = Recorder::new();
        prepare(
            &[anthropic()],
            &request(
                "https://api.anthropic.com/v1/messages",
                &[
                    ("x-api-key", "{{secret:anthropic}}"),
                    ("authorization", "Bearer {{secret:anthropic}}"),
                ],
            ),
            recorder.f(),
        )
        .expect("both headers are on the allowlist");
        assert_eq!(recorder.asked().len(), 1);
    }

    #[test]
    fn a_missing_key_surfaces_as_a_clear_error() {
        let error = refusal(
            prepare(
                &[anthropic()],
                &request(
                    "https://api.anthropic.com/v1/messages",
                    &[("x-api-key", "{{secret:anthropic}}")],
                ),
                |_| Err(CommandError::new("no_key", "Add an API key.")),
            ),
            "no key",
        );
        assert_eq!(error.code, "no_key");
    }

    #[test]
    fn placeholder_parsing_is_not_fooled_by_partial_syntax() {
        assert_eq!(
            placeholder_provider("{{secret:anthropic}}"),
            Some("anthropic")
        );
        assert_eq!(
            placeholder_provider("Bearer {{secret:openai}} x"),
            Some("openai")
        );
        assert_eq!(placeholder_provider("{{secret:unclosed"), None);
        assert_eq!(placeholder_provider("no placeholder"), None);
        assert_eq!(placeholder_provider("{{notsecret:anthropic}}"), None);
    }

    #[test]
    fn substitution_replaces_every_occurrence_of_its_own_placeholder() {
        assert_eq!(
            substitute("a {{secret:x}} b {{secret:x}}", "x", "K"),
            "a K b K"
        );
        // A placeholder for a different id is left alone here; `prepare`
        // refuses the request before this point.
        assert_eq!(substitute("{{secret:y}}", "x", "K"), "{{secret:y}}");
    }

    #[test]
    fn a_custom_provider_is_pinned_to_the_host_it_was_configured_with() {
        let local = Provider {
            id: "ollama".into(),
            label: "Ollama".into(),
            kind: ProviderKind::OpenAiCompatible,
            base_url: "https://models.internal.example:8443".into(),
            model: "llama".into(),
            has_key: false,
            key_hint: None,
        };
        let recorder = Recorder::new();
        let mut req = request(
            "https://models.internal.example:8443/v1/chat/completions",
            &[],
        );
        req.provider_id = "ollama".into();
        prepare(std::slice::from_ref(&local), &req, recorder.f()).expect("its own host is fine");

        // A different port is a different pinned destination.
        let mut wrong = request(
            "https://models.internal.example:9999/v1/chat/completions",
            &[],
        );
        wrong.provider_id = "ollama".into();
        let error = refusal(
            prepare(&[local], &wrong, recorder.f()),
            "port is part of the host",
        );
        assert_eq!(error.code, "host_not_allowed");
    }
}
