//! The NoteBrowse desktop host.
//!
//! This process owns everything privileged: the vault root, the filesystem, the
//! index, secrets, and network egress. The webview owns none of it and reaches
//! it only through the commands registered below — the capability manifest
//! exposes no filesystem, shell, HTTP, or dialog plugin to JavaScript.

mod agents_md;
mod appdata;
mod commands;
mod error;
mod indexing;
mod links;
mod logging;
mod protocol;
mod providers;
mod shim;
mod state;
mod trust;

use tauri::{Emitter, Manager};

use crate::appdata::Paths;
use crate::state::AppState;

pub fn run() {
    let _log_guard = logging::init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        // The preview scheme. A *different origin* from the application, which
        // is what makes the sandboxed frame's origin opaque and keeps Tauri's
        // IPC out of note content.
        .register_asynchronous_uri_scheme_protocol(protocol::SCHEME, |ctx, request, responder| {
            // Served off the UI thread: rendering a note is real work, and
            // a slow note must not freeze the application.
            let app = ctx.app_handle().clone();
            std::thread::spawn(move || protocol::handle(&app, request, responder));
        })
        .on_page_load(|webview, payload| {
            // Useful when the window comes up blank: it says whether the
            // webview reached our document at all.
            tracing::debug!(
                label = webview.label(),
                url = %payload.url(),
                event = ?payload.event(),
                "webview page load"
            );
        })
        .setup(|app| {
            let paths =
                Paths::resolve(app.handle()).map_err(|e| std::io::Error::other(e.to_string()))?;
            tracing::info!(
                data = %paths.data_dir().display(),
                cache = %paths.cache_dir().display(),
                "NoteBrowse starting"
            );
            let settings = appdata::read_json_lenient::<commands::app::AppSettings>(&paths.settings_file())
                .unwrap_or_default().sanitized();
            // Document-start injection is native, not an inline script allowed by CSP.
            // Guard subframes because Windows also injects initialization scripts there.
            let script = format!(r#"(() => {{
                if (window !== window.top) return;
                const preference = {};
                const theme = preference === 'system' ? (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light') : preference;
                const apply = () => {{
                    if (!document.documentElement) return false;
                    document.documentElement.dataset.theme = theme;
                    document.documentElement.style.colorScheme = theme === 'hc' ? 'dark' : theme;
                    return true;
                }};
                if (!apply()) {{
                    const observer = new MutationObserver(() => {{ if (apply()) observer.disconnect(); }});
                    observer.observe(document, {{childList: true, subtree: true}});
                }}
            }})();"#, serde_json::to_string(&settings.theme)?);
            app.manage(AppState::new(paths).map_err(|e| std::io::Error::other(e.to_string()))?);
            let window = tauri::WebviewWindowBuilder::from_config(app, &app.config().app.windows[0])?
                .initialization_script(script)
                .build()?;
            let resolved = resolve_theme(&settings.theme, window.theme()? == tauri::Theme::Dark);
            let color = match resolved {
                "dark" => tauri::window::Color(23, 23, 26, 255),
                "hc" => tauri::window::Color(0, 0, 0, 255),
                _ => tauri::window::Color(250, 249, 247, 255),
            };
            window.set_background_color(Some(color))?;
            window.show()?;
            let _ = window.set_focus();

            #[cfg(debug_assertions)]
            if std::env::var_os("NB_DEVTOOLS").is_some() {
                if let Some(window) = app.get_webview_window("main") {
                    window.open_devtools();
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            agents_md::vault_has_agents_md,
            agents_md::vault_write_agents_md,
            commands::agent::agent_apply_change_set,
            commands::agent::agent_audit_append,
            commands::agent::agent_audit_tail,
            commands::agent::agent_authorize,
            commands::agent::agent_undo_change_set,
            commands::agent::agent_validate_change_set,
            commands::app::app_clear_draft,
            commands::app::app_get_settings,
            commands::app::app_info,
            commands::app::app_finish_close,
            commands::app::app_list_drafts,
            commands::app::app_load_agent_session,
            commands::app::app_load_session,
            commands::app::app_log,
            commands::app::app_pick_folder,
            commands::app::app_save_agent_session,
            commands::app::app_save_draft,
            commands::app::app_save_session,
            commands::app::app_set_settings,
            commands::export::export_note_html,
            commands::export::export_note_to_file,
            commands::index::index_backlinks,
            commands::index::index_files_with_tag,
            commands::index::index_outgoing_links,
            commands::index::index_outline,
            commands::index::index_quick_open,
            commands::index::index_recent_notes,
            commands::index::index_rescan,
            commands::index::index_search,
            commands::index::index_state,
            commands::index::index_suggest_notes,
            commands::index::index_tags,
            commands::index::index_unresolved_links,
            commands::net::net_cancel,
            commands::net::net_probe,
            commands::net::net_request_stream,
            commands::preview::note_toggle_task,
            commands::preview::preview_config,
            commands::preview::preview_open_external,
            commands::preview::trust_grant,
            commands::preview::trust_revoke,
            commands::preview::trust_revoke_all,
            commands::preview::trust_state,
            commands::secrets::providers_list,
            commands::secrets::providers_remove,
            commands::secrets::providers_upsert,
            commands::secrets::secrets_delete,
            commands::secrets::secrets_has,
            commands::secrets::secrets_set,
            commands::styles::style_clear_cache,
            commands::styles::style_put_compiled,
            commands::styles::style_read_import,
            commands::styles::style_request,
            commands::vault::app_forget_vault,
            commands::vault::app_recent_vaults,
            commands::vault::vault_close,
            commands::vault::vault_create_folder,
            commands::vault::vault_create_note,
            commands::vault::vault_delete,
            commands::vault::vault_info,
            commands::vault::vault_list_dir,
            commands::vault::vault_open,
            commands::vault::vault_read_text,
            commands::vault::vault_import_attachment,
            commands::vault::vault_rename,
            commands::vault::vault_rename_preview,
            commands::vault::vault_save_as,
            commands::vault::vault_restore_from_trash,
            commands::vault::vault_set_draft,
            commands::vault::vault_set_workspace,
            commands::vault::vault_stat,
            commands::vault::vault_write_text,
        ])
        .build(tauri::generate_context!())
        .expect("error while building NoteBrowse")
        .run(|app, event| {
            // Native Quit (including Cmd+Q) must flush just like window close.
            if let tauri::RunEvent::ExitRequested { code: None, api, .. } = event {
                if let Some(window) = app.get_webview_window("main") {
                    api.prevent_exit();
                    let _ = window.emit("settings:close", ());
                }
            }
        });
}

fn resolve_theme(theme: &str, os_dark: bool) -> &'static str {
    match theme {
        "light" => "light",
        "dark" => "dark",
        "hc" => "hc",
        _ if os_dark => "dark",
        _ => "light",
    }
}

#[cfg(test)]
mod theme_tests {
    #[test]
    fn resolves_preference_and_os() {
        for (preference, dark, expected) in [
            ("system", true, "dark"),
            ("system", false, "light"),
            ("hc", false, "hc"),
            ("dark", false, "dark"),
            ("light", true, "light"),
            ("bad", true, "dark"),
        ] {
            assert_eq!(super::resolve_theme(preference, dark), expected);
        }
    }
}
