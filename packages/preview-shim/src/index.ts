/**
 * `@notebrowse/preview-shim` — the small script NoteBrowse injects into note
 * previews.
 *
 * It runs inside the sandboxed, opaque-origin preview frame, which has no Tauri
 * IPC. Its only channel to the application is `postMessage`.
 */
export const PREVIEW_SHIM_VERSION = '0.1.0';
