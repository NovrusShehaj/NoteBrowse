//! CSS diagnostics.
//!
//! Invalid CSS never blocks a preview — browsers skip rules they cannot parse,
//! and so do we. The author gets a diagnostic in the styles chip instead.

use lightningcss::stylesheet::{ParserOptions, StyleSheet};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct StyleDiagnostic {
    /// Vault-relative file the diagnostic belongs to.
    pub file: String,
    pub severity: Severity,
    pub message: String,
    /// 1-based line, when known.
    pub line: Option<u32>,
    pub column: Option<u32>,
}

/// Parse a stylesheet and report what is wrong with it.
pub fn check(file: &str, source: &str) -> Vec<StyleDiagnostic> {
    let mut out = Vec::new();

    // `@plugin` and `@config` would load user JavaScript into the compiler, so
    // they are refused with a clear message rather than silently ignored.
    for (i, line) in source.lines().enumerate() {
        let t = line.trim_start();
        for directive in ["@plugin", "@config"] {
            if t.starts_with(directive) {
                out.push(StyleDiagnostic {
                    file: file.to_string(),
                    severity: Severity::Error,
                    message: format!(
                        "{directive} is not supported: it would run JavaScript from the vault \
                         inside NoteBrowse. Use plain CSS or Tailwind's CSS-first \
                         @theme / @utility directives instead."
                    ),
                    line: Some(i as u32 + 1),
                    column: Some(1),
                });
            }
        }
    }

    match StyleSheet::parse(source, ParserOptions::default()) {
        Ok(_) => {}
        Err(e) => {
            let (line, column) = e
                .loc
                .as_ref()
                .map(|l| (Some(l.line + 1), Some(l.column)))
                .unwrap_or((None, None));
            out.push(StyleDiagnostic {
                file: file.to_string(),
                severity: Severity::Error,
                message: e.kind.to_string(),
                line,
                column,
            });
        }
    }
    out
}

/// Check every file in a cascade.
pub fn check_all(files: &[(String, String)]) -> Vec<StyleDiagnostic> {
    files.iter().flat_map(|(f, src)| check(f, src)).collect()
}
