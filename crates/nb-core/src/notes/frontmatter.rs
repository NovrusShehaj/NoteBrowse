//! YAML front matter.
//!
//! Front matter is *data written by the user*, not configuration NoteBrowse
//! obeys blindly. It can set a display title, tags, aliases, and opt a note out
//! of folder styling. It can never grant a permission, enable scripts, or change
//! where a file may be written — those decisions live outside the vault.

use serde::{Deserialize, Serialize};

/// Recognised front-matter keys. Unknown keys are preserved in `extra` so other
/// tools' metadata survives a NoteBrowse round trip.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FrontMatter {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    /// `notebrowse-styles: off` opts this note out of the folder style cascade.
    #[serde(default)]
    pub styles_off: bool,
    /// Everything else, as JSON, so it can be indexed and shown without loss.
    ///
    /// Typed as an opaque record on the TypeScript side: the keys come from the
    /// user's notes, so there is nothing to promise about their shape.
    #[serde(default)]
    #[cfg_attr(feature = "ts", ts(type = "Record<string, unknown>"))]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// Front matter plus the body with the block removed, and the number of lines
/// the block occupied so editor line numbers stay accurate.
#[derive(Debug, Clone)]
pub struct Split<'a> {
    pub front_matter: FrontMatter,
    pub body: &'a str,
    /// Lines consumed by the front-matter block (0 when there was none).
    pub body_line_offset: usize,
    /// Parse error, if the block was present but malformed. The body is still
    /// returned so a broken header never hides the note.
    pub error: Option<String>,
}

/// Separate a leading `---` fenced YAML block from the note body.
pub fn split(source: &str) -> Split<'_> {
    fn empty(s: &str) -> Split<'_> {
        Split {
            front_matter: FrontMatter::default(),
            body: s,
            body_line_offset: 0,
            error: None,
        }
    }

    let trimmed = source.strip_prefix('\u{FEFF}').unwrap_or(source);
    let rest = match trimmed
        .strip_prefix("---\n")
        .or_else(|| trimmed.strip_prefix("---\r\n"))
    {
        Some(r) => r,
        None => return empty(source),
    };

    // Find the closing fence at the start of a line.
    let mut offset = 0usize;
    let mut yaml_end = None;
    for line in rest.split_inclusive('\n') {
        let t = line.trim_end_matches(['\n', '\r']);
        if t == "---" || t == "..." {
            yaml_end = Some(offset);
            offset += line.len();
            break;
        }
        offset += line.len();
    }
    let Some(yaml_end) = yaml_end else {
        return empty(source);
    };

    let yaml = &rest[..yaml_end];
    let body = &rest[offset..];
    let consumed = &trimmed[..trimmed.len() - body.len()];
    let body_line_offset = consumed.lines().count();

    match parse_yaml(yaml) {
        Ok(fm) => Split {
            front_matter: fm,
            body,
            body_line_offset,
            error: None,
        },
        Err(e) => Split {
            front_matter: FrontMatter::default(),
            body,
            body_line_offset,
            error: Some(e),
        },
    }
}

fn parse_yaml(yaml: &str) -> Result<FrontMatter, String> {
    if yaml.trim().is_empty() {
        return Ok(FrontMatter::default());
    }
    let value: serde_yaml_ng::Value =
        serde_yaml_ng::from_str(yaml).map_err(|e| format!("invalid YAML front matter: {e}"))?;
    let json = yaml_to_json(&value);
    let serde_json::Value::Object(map) = json else {
        return Err("front matter must be a mapping".into());
    };

    let mut fm = FrontMatter::default();
    for (k, v) in map {
        match k.as_str() {
            "title" => fm.title = v.as_str().map(str::to_string),
            "tags" => fm.tags = string_list(&v),
            "alias" | "aliases" => fm.aliases = string_list(&v),
            "notebrowse-styles" | "notebrowse_styles" => {
                fm.styles_off = matches!(v.as_str(), Some(s) if s.eq_ignore_ascii_case("off"))
                    || v.as_bool() == Some(false);
            }
            _ => {
                fm.extra.insert(k, v);
            }
        }
    }
    // Normalise tags: strip a leading '#', drop empties, dedupe.
    let mut seen = std::collections::HashSet::new();
    fm.tags = std::mem::take(&mut fm.tags)
        .into_iter()
        .map(|t| t.trim().trim_start_matches('#').to_string())
        .filter(|t| !t.is_empty())
        .filter(|t| seen.insert(t.to_lowercase()))
        .collect();
    Ok(fm)
}

/// Accept both `tags: [a, b]` and `tags: a b` / `tags: a, b`.
fn string_list(v: &serde_json::Value) -> Vec<String> {
    match v {
        serde_json::Value::Array(items) => items
            .iter()
            .filter_map(|i| {
                i.as_str()
                    .map(str::to_string)
                    .or_else(|| i.as_i64().map(|n| n.to_string()))
            })
            .collect(),
        serde_json::Value::String(s) => s
            .split([',', ' '])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

fn yaml_to_json(v: &serde_yaml_ng::Value) -> serde_json::Value {
    use serde_json::Value as J;
    use serde_yaml_ng::Value as Y;
    match v {
        Y::Null => J::Null,
        Y::Bool(b) => J::Bool(*b),
        Y::Number(n) => n
            .as_i64()
            .map(J::from)
            .or_else(|| {
                n.as_f64()
                    .and_then(serde_json::Number::from_f64)
                    .map(J::Number)
            })
            .unwrap_or(J::Null),
        Y::String(s) => J::String(s.clone()),
        Y::Sequence(items) => J::Array(items.iter().map(yaml_to_json).collect()),
        Y::Mapping(map) => J::Object(
            map.iter()
                .filter_map(|(k, v)| {
                    let key = match k {
                        Y::String(s) => s.clone(),
                        Y::Number(n) => n.to_string(),
                        Y::Bool(b) => b.to_string(),
                        _ => return None,
                    };
                    Some((key, yaml_to_json(v)))
                })
                .collect(),
        ),
        Y::Tagged(t) => yaml_to_json(&t.value),
    }
}
