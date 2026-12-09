//! The line-preserving config writer.
//!
//! The writer changes only the lines that it edits. It keeps the
//! user's comments and the order of the lines.

use crate::INCLUDE_KEY;

/// Sets `key = value` in config text.
///
/// If the key exists, the writer replaces the value on the first line
/// that has the key. The rest of the line's spacing is kept. If the
/// key does not exist, the writer appends `key = value` at the end.
/// Comments and line order do not change.
///
/// For a list key, this replaces only the first occurrence. List
/// editing comes with the settings GUI.
pub fn set_value(text: &str, key: &str, value: &str) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    let mut replaced = false;
    for raw in text.lines() {
        if !replaced && let Some(new_line) = replace_line(raw, key, value) {
            out.push_str(&new_line);
            out.push('\n');
            replaced = true;
            continue;
        }
        out.push_str(raw);
        out.push('\n');
    }
    if !replaced {
        out.push_str(key);
        out.push_str(" = ");
        out.push_str(value);
        out.push('\n');
    }
    out
}

/// If `raw` is a `key = value` line for `key`, returns the line with
/// the new value. Keeps the original spacing around the key and the
/// `=`. Returns `None` for comments, blank lines, other keys, and
/// include lines.
fn replace_line(raw: &str, key: &str, value: &str) -> Option<String> {
    let trimmed = raw.trim_start();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let (line_key, _rest) = trimmed.split_once('=')?;
    let line_key_trimmed = line_key.trim_end();
    if line_key_trimmed != key || line_key_trimmed == INCLUDE_KEY {
        return None;
    }
    let indent = &raw[..raw.len() - trimmed.len()];
    let spacing = &line_key[line_key_trimmed.len()..];
    Some(format!("{indent}{line_key_trimmed}{spacing}= {value}"))
}
