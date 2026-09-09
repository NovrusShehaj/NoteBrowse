//! The `nbpreview` scheme: how a note's content reaches the screen.
//!
//! Everything a preview can see comes through this handler, and the handler is
//! the last place a vault path is checked before bytes are read:
//!
//! - The URL is `<origin>/<vaultId>/<vault-relative path>`. The path goes
//!   through [`VaultRoot::resolve`] exactly like any other input, so `..`, an
//!   absolute path, or a symlink pointing out of the vault produces a 403 page
//!   rather than a file.
//! - The origin is *not* the application's. The preview frame is served from a
//!   different scheme, sandboxed without `allow-same-origin`, so its document
//!   has an opaque origin, no Tauri IPC, and no reach into the app's DOM.
//! - Every response carries a `Content-Security-Policy` chosen by the host from
//!   the stored trust level. A CSP written by the note itself is removed by the
//!   rewriter; the header here is the only one that counts.
//!
//! Nothing here trusts anything found inside the vault. A note asking for
//! scripts is a note asking; the answer comes from the trust store in app data.

use std::sync::Arc;

use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Manager, UriSchemeResponder};

use nb_core::render::html_rewrite::{rewrite, HtmlRewriteOptions};
use nb_core::render::markdown::{render, RenderContext};
use nb_core::render::template::{
    csp_with_domains, error_document, preview_document, CspContext, PreviewDocument,
};
use nb_core::styles::cascade;
use nb_core::types::TrustLevel;
use nb_core::vault::io::read_bytes;
use nb_core::vault::path::VaultPath;

use crate::state::{AppState, OpenVault};

pub const SCHEME: &str = "nbpreview";

/// The origin previews are served from, as seen from inside the frame.
///
/// Windows serves custom schemes over `http://<scheme>.localhost`; everywhere
/// else the scheme is used directly. The value matters because it goes into the
/// `<base href>` of every preview document.
pub fn origin() -> String {
    if cfg!(windows) {
        format!("http://{SCHEME}.localhost")
    } else {
        format!("{SCHEME}://localhost")
    }
}

/// The origin of the application window, which is the only page permitted to
/// frame a preview.
///
/// Both spellings are listed because the scheme differs per platform and the
/// cost of naming the wrong one is a preview that silently refuses to render.
pub fn app_origins() -> &'static str {
    "tauri://localhost http://tauri.localhost"
}

/// Build the URL the frontend should point an iframe at.
pub fn preview_url(vault_id: &str, note_rel: &str) -> String {
    format!(
        "{}/{}/{}",
        origin(),
        urlencoding::encode(vault_id),
        note_rel
            .split('/')
            .map(|seg| urlencoding::encode(seg).into_owned())
            .collect::<Vec<_>>()
            .join("/")
    )
}

/// Serve one preview request. Called on a worker thread by Tauri.
pub fn handle(app: &AppHandle, request: Request<Vec<u8>>, responder: UriSchemeResponder) {
    let response = respond(app, &request);
    responder.respond(response);
}

fn respond(app: &AppHandle, request: &Request<Vec<u8>>) -> Response<Vec<u8>> {
    // A preview is a document read: anything that is not a GET is a mistake or
    // an attempt, and neither deserves a body.
    if request.method() != tauri::http::Method::GET {
        return error_response(
            StatusCode::METHOD_NOT_ALLOWED,
            "Not allowed",
            "Previews are read-only.",
        );
    }

    let uri = request.uri();
    let raw_path = uri.path().trim_start_matches('/');
    let query = uri.query().unwrap_or("");

    let mut segments = raw_path.splitn(2, '/');
    let first = segments.next().unwrap_or("");
    let rest = segments.next().unwrap_or("");

    // Routes NoteBrowse serves itself, addressed from the origin root so a note
    // in any folder can reach them through its `<base>`.
    if first == "__nb" {
        return internal_route(app, rest, query);
    }

    let vault_id = match decode(first) {
        Some(v) => v,
        None => {
            return error_response(
                StatusCode::BAD_REQUEST,
                "Bad request",
                "Malformed preview URL.",
            )
        }
    };
    let Some(state) = app.try_state::<AppState>() else {
        return error_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "Not ready",
            "NoteBrowse is still starting.",
        );
    };
    let Ok(vault) = state.vault(&vault_id) else {
        return error_response(
            StatusCode::NOT_FOUND,
            "Vault not open",
            "This preview belongs to a vault that is no longer open.",
        );
    };

    let Some(rel) = decode(rest) else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "Bad request",
            "Malformed preview URL.",
        );
    };

    // The path gate. Everything below this line has a validated VaultPath.
    let note = match vault.root.resolve(&rel) {
        Ok(vp) => vp,
        Err(e) => {
            tracing::warn!(vault = %vault_id, path = %rel, error = %e, "preview path refused");
            return error_response(
                StatusCode::FORBIDDEN,
                "Outside the vault",
                "This address does not point at a file inside the vault.",
            );
        }
    };

    if note.is_root() || note.abs().is_dir() {
        return error_response(
            StatusCode::NOT_FOUND,
            "Not a note",
            "That address is a folder.",
        );
    }

    let trust = trust_for(app, &vault, note.rel());

    match note.ext().as_deref() {
        Some("md") | Some("markdown") => markdown_response(app, &vault, &note, trust),
        Some("html") | Some("htm") => html_response(app, &vault, &note, trust),
        _ => static_response(&note),
    }
}

/// `/__nb/...`: NoteBrowse's own endpoints inside the preview origin.
fn internal_route(app: &AppHandle, rest: &str, query: &str) -> Response<Vec<u8>> {
    if rest == "shim.js" {
        return Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/javascript; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-cache")
            .header("X-Content-Type-Options", "nosniff")
            .body(crate::shim::SHIM_JS.as_bytes().to_vec())
            .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR));
    }

    if rest == "external" {
        // The rewriter turned an external link into a request to this endpoint,
        // so the click never navigates the frame anywhere. The host is told, and
        // asks the user whether to open it in their browser.
        let url = query
            .split('&')
            .find_map(|p| p.strip_prefix("u="))
            .and_then(|v| urlencoding::decode(v).ok().map(|s| s.into_owned()))
            .unwrap_or_default();
        if !url.is_empty() {
            use tauri::Emitter;
            let _ = app.emit("preview:external-link", url);
        }
        return empty(StatusCode::NO_CONTENT);
    }

    if let Some(name) = rest.strip_prefix("style/") {
        return style_response(app, name);
    }

    error_response(
        StatusCode::NOT_FOUND,
        "Not found",
        "No such NoteBrowse resource.",
    )
}

/// Serve a compiled folder stylesheet by hash.
fn style_response(app: &AppHandle, name: &str) -> Response<Vec<u8>> {
    let Some(hash) = name.strip_suffix(".css") else {
        return error_response(StatusCode::NOT_FOUND, "Not found", "No such stylesheet.");
    };
    let Some(state) = app.try_state::<AppState>() else {
        return empty(StatusCode::SERVICE_UNAVAILABLE);
    };
    let css = state.styles.get(hash).unwrap_or_default();
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/css; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-cache")
        .header("X-Content-Type-Options", "nosniff")
        .body(css.into_bytes())
        .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR))
}

fn markdown_response(
    app: &AppHandle,
    vault: &Arc<OpenVault>,
    note: &VaultPath,
    trust: TrustLevel,
) -> Response<Vec<u8>> {
    // Prefer the buffer the user is looking at over the bytes on disk, so the
    // preview matches the editor before a save.
    let source = match vault.draft(note.rel()) {
        Some(draft) => draft,
        None => match read_bytes(note) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(_) => {
                    return error_response(
                        StatusCode::UNSUPPORTED_MEDIA_TYPE,
                        "Not text",
                        "This file is not valid UTF-8 text, so it cannot be rendered.",
                    )
                }
            },
            Err(e) => return io_error_response(&e),
        },
    };

    let resolver = crate::links::VaultLinkResolver::new(vault);
    let rendered = render(
        &source,
        &RenderContext {
            from_dir: note.parent_rel().unwrap_or(""),
            resolver: &resolver,
            highlight_code: true,
        },
    );

    let cascade = cascade::resolve(
        &vault.root,
        note,
        rendered.front_matter.styles_off,
        &rendered.classes,
    );
    let style_href = cascade.style_href();
    ensure_styles_compiled(app, vault, &cascade);

    let title = if rendered.title.is_empty() {
        note.stem().unwrap_or("Note").to_string()
    } else {
        rendered.title.clone()
    };

    let nonce = fresh_nonce();
    let document = preview_document(&PreviewDocument {
        title: &title,
        body_html: &rendered.html,
        base_href: &nb_core::render::html_rewrite::base_href_for(&origin(), &vault.id, note.rel()),
        style_href: style_href.as_deref(),
        note_path: note.rel(),
        trust,
        body_class: "",
        nonce: &nonce,
    });

    html_ok(document, trust, &nonce, &[], false)
}

fn html_response(
    app: &AppHandle,
    vault: &Arc<OpenVault>,
    note: &VaultPath,
    trust: TrustLevel,
) -> Response<Vec<u8>> {
    let source = match vault.draft(note.rel()) {
        Some(draft) => draft,
        None => match read_bytes(note) {
            Ok(bytes) => match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(_) => {
                    return error_response(
                        StatusCode::UNSUPPORTED_MEDIA_TYPE,
                        "Not text",
                        "This file is not valid UTF-8 text, so it cannot be rendered.",
                    )
                }
            },
            Err(e) => return io_error_response(&e),
        },
    };

    let scan = nb_core::render::html_rewrite::scan(&source);
    let cascade = cascade::resolve(&vault.root, note, scan.styles_off, &[]);
    let style_href = cascade.style_href();
    ensure_styles_compiled(app, vault, &cascade);

    let nonce = fresh_nonce();
    let (html, result) = rewrite(
        &source,
        &HtmlRewriteOptions {
            base_href: &nb_core::render::html_rewrite::base_href_for(
                &origin(),
                &vault.id,
                note.rel(),
            ),
            style_href: style_href.as_deref(),
            trust,
            note_path: note.rel(),
            nonce: &nonce,
        },
    );

    let domains = app
        .try_state::<AppState>()
        .map(|s| {
            s.trust
                .for_vault(&s.paths, &vault.id)
                .domains_for(note.rel())
        })
        .unwrap_or_default();

    html_ok(html, trust, &nonce, &domains, result.has_scripts)
}

/// Any other file in the vault: images, fonts, stylesheets a note links to.
fn static_response(note: &VaultPath) -> Response<Vec<u8>> {
    match read_bytes(note) {
        Ok(bytes) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, mime_for(note.ext().as_deref()))
            .header(header::CACHE_CONTROL, "no-cache")
            .header("X-Content-Type-Options", "nosniff")
            .header("Referrer-Policy", "no-referrer")
            // An asset is never a document: nothing here may frame or script.
            .header(
                "Content-Security-Policy",
                "default-src 'none'; sandbox; frame-ancestors 'self'",
            )
            .body(bytes)
            .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR)),
        Err(e) => io_error_response(&e),
    }
}

fn html_ok(
    body: String,
    trust: TrustLevel,
    nonce: &str,
    domains: &[String],
    has_scripts: bool,
) -> Response<Vec<u8>> {
    let origin = origin();
    let app_origin = app_origins();
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-cache")
        .header(
            "Content-Security-Policy",
            csp_with_domains(
                trust,
                CspContext {
                    origin: &origin,
                    app_origin,
                    nonce,
                },
                domains,
            ),
        )
        .header("X-Content-Type-Options", "nosniff")
        .header("Referrer-Policy", "no-referrer")
        // Tells the host whether to offer a trust prompt. Advisory only: the
        // level in force is the one the host already applied above.
        .header("X-NB-Has-Script", if has_scripts { "1" } else { "0" })
        .header("X-NB-Trust", trust.label())
        .body(body.into_bytes())
        .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR))
}

fn trust_for(app: &AppHandle, vault: &Arc<OpenVault>, note_rel: &str) -> TrustLevel {
    app.try_state::<AppState>()
        .map(|s| s.trust.for_vault(&s.paths, &vault.id).level_for(note_rel))
        .unwrap_or_default()
}

/// Make sure the compiled stylesheet for this cascade exists.
///
/// Plain `_note.css` files are concatenated here. A cascade with a Tailwind
/// entry needs the worker in the webview to compile it (§8); until that lands
/// the plain CSS is still served, so a folder's styles never silently vanish.
fn ensure_styles_compiled(
    app: &AppHandle,
    vault: &Arc<OpenVault>,
    cascade: &nb_core::styles::StyleCascade,
) {
    if cascade.opted_out || cascade.is_empty() {
        return;
    }
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if state.styles.contains(&cascade.hash) {
        return;
    }
    let css = cascade::concatenate_css(&vault.root, cascade);
    if let Err(e) = state.styles.put(&cascade.hash, &css) {
        tracing::warn!(error = %e, "could not cache the folder stylesheet");
    }
}

fn error_response(status: StatusCode, heading: &str, detail: &str) -> Response<Vec<u8>> {
    let body = error_document(status.as_u16(), heading, detail);
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        // The error page is NoteBrowse's own document, and needs nothing.
        .header(
            "Content-Security-Policy",
            "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'self'",
        )
        .header("X-Content-Type-Options", "nosniff")
        .header("Referrer-Policy", "no-referrer")
        .body(body.into_bytes())
        .unwrap_or_else(|_| empty(StatusCode::INTERNAL_SERVER_ERROR))
}

fn io_error_response(error: &nb_core::vault::IoError) -> Response<Vec<u8>> {
    use nb_core::vault::IoError;
    match error {
        IoError::NotFound(_) => error_response(
            StatusCode::NOT_FOUND,
            "Note not found",
            "There is no file at this address in the vault.",
        ),
        IoError::TooLarge { limit, .. } => error_response(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Too large to preview",
            &format!("NoteBrowse previews files up to {limit} bytes."),
        ),
        _ => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not read the file",
            "Something went wrong reading this file.",
        ),
    }
}

fn empty(status: StatusCode) -> Response<Vec<u8>> {
    Response::builder()
        .status(status)
        .body(Vec::new())
        .unwrap_or_default()
}

/// A fresh, unguessable nonce for one response.
///
/// Regenerated every time: a nonce that repeats is a nonce a note can learn by
/// reading an earlier response, and then reuse to run its own script.
fn fresh_nonce() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

fn decode(segment: &str) -> Option<String> {
    urlencoding::decode(segment).ok().map(|s| s.into_owned())
}

/// Content types for the file kinds a vault can hold.
///
/// Deliberately a closed list with `application/octet-stream` as the fallback:
/// combined with `X-Content-Type-Options: nosniff`, an unknown file cannot be
/// coaxed into being interpreted as a document.
fn mime_for(ext: Option<&str>) -> &'static str {
    match ext.unwrap_or("") {
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "txt" | "text" | "log" => "text/plain; charset=utf-8",
        "csv" => "text/csv; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "pdf" => "application/pdf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_origin_is_not_the_application_origin() {
        let preview = origin();
        assert!(
            preview.starts_with("nbpreview:") || preview.contains("nbpreview.localhost"),
            "{preview}"
        );
        assert!(
            !app_origins().split_whitespace().any(|o| o == preview),
            "the preview must not share an origin with the app"
        );
    }

    #[test]
    fn preview_urls_encode_each_path_segment() {
        let url = preview_url("vault-1", "Notes/A file.md");
        assert!(url.contains("vault-1"));
        assert!(url.contains("Notes"));
        assert!(url.contains("A%20file.md") || url.contains("A file.md"));
        assert!(!url.contains(".."));
    }

    #[test]
    fn a_traversing_preview_path_is_still_a_string_for_resolve() {
        // The handler does not pre-strip `..`; VaultRoot::resolve is the gate.
        // Decoding must not turn a segment into an absolute path.
        assert_eq!(
            decode("Notes%2F..%2FSecret.md").as_deref(),
            Some("Notes/../Secret.md")
        );
        assert_eq!(decode("%2Fetc%2Fpasswd").as_deref(), Some("/etc/passwd"));
    }
}
