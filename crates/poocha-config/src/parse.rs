//! The config file parser.

use std::fmt;
use std::path::PathBuf;

use crate::INCLUDE_KEY;

/// A parse error. `line` is the 1-based line number, or 0 for an error
/// with no line (a missing file, a command-line flag).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line == 0 {
            write!(f, "{}", self.message)
        } else {
            write!(f, "line {}: {}", self.line, self.message)
        }
    }
}

impl std::error::Error for ConfigError {}

/// One item from a config file, in line order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    /// A `key = value` line.
    Entry {
        key: String,
        value: String,
        line: usize,
    },
    /// An `include = path` line.
    Include { path: PathBuf, line: usize },
}

/// The result of parsing one config file.
#[derive(Debug, Default)]
pub struct ParseResult {
    /// The items in line order.
    pub items: Vec<Item>,
    /// The errors. Parsing continues after an error.
    pub errors: Vec<ConfigError>,
}

/// Parses one config file. The result keeps the line order, so the
/// caller can resolve includes in place.
pub fn parse(text: &str) -> ParseResult {
    let mut result = ParseResult::default();
    for (index, raw) in text.lines().enumerate() {
        let line = index + 1;
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((key, value)) = trimmed.split_once('=') else {
            result.errors.push(ConfigError {
                line,
                message: format!("no \"=\" in \"{trimmed}\""),
            });
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() {
            result.errors.push(ConfigError {
                line,
                message: format!("empty key in \"{trimmed}\""),
            });
            continue;
        }
        if key == INCLUDE_KEY {
            if value.is_empty() {
                result.errors.push(ConfigError {
                    line,
                    message: "include needs a path".to_string(),
                });
                continue;
            }
            result.items.push(Item::Include {
                path: PathBuf::from(value),
                line,
            });
        } else {
            result.items.push(Item::Entry {
                key: key.to_string(),
                value: value.to_string(),
                line,
            });
        }
    }
    result
}

/// Parses one command-line flag of the form `--key=value`. Returns the
/// key and the value. Returns an error for other forms.
pub fn parse_flag(flag: &str) -> Result<(String, String), ConfigError> {
    let err = || ConfigError {
        line: 0,
        message: format!("bad flag \"{flag}\": use --key=value"),
    };
    let body = flag.strip_prefix("--").ok_or_else(err)?;
    let (key, value) = body.split_once('=').ok_or_else(err)?;
    if key.is_empty() {
        return Err(err());
    }
    Ok((key.to_string(), value.to_string()))
}
