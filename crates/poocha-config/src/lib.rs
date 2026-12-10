//! poocha-config: the poocha config file parser and writer.
//!
//! Syntax: `key = value`, one setting on each line. Lines that start
//! with `#` are comments. Comments are on their own lines. Repeat a
//! list key to add more values. The `include` key loads another file.
//!
//! The parse path does no I/O. The caller reads and writes the files.

mod parse;
mod write;

pub use parse::{ConfigError, Item, ParseResult, parse, parse_flag};
pub use write::set_value;

use std::fmt;
use std::path::{Path, PathBuf};

/// The key that loads another config file.
pub const INCLUDE_KEY: &str = "include";

/// The largest include depth. Deeper nesting is an error.
pub const MAX_INCLUDE_DEPTH: usize = 8;

/// An RGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    /// Parses `#rrggbb` or a basic color name.
    pub fn parse(text: &str) -> Result<Color, String> {
        let named = match text {
            "black" => Some((0x00, 0x00, 0x00)),
            "red" => Some((0xcc, 0x00, 0x00)),
            "green" => Some((0x00, 0xcc, 0x00)),
            "yellow" => Some((0xcc, 0xcc, 0x00)),
            "blue" => Some((0x00, 0x00, 0xcc)),
            "magenta" => Some((0xcc, 0x00, 0xcc)),
            "cyan" => Some((0x00, 0xcc, 0xcc)),
            "white" => Some((0xcc, 0xcc, 0xcc)),
            _ => None,
        };
        if let Some((r, g, b)) = named {
            return Ok(Color { r, g, b });
        }
        let hex = text
            .strip_prefix('#')
            .ok_or_else(|| format!("bad color \"{text}\": use #rrggbb or a color name"))?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("bad color \"{text}\": use #rrggbb or a color name"));
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).unwrap();
        Ok(Color {
            r: byte(0),
            g: byte(2),
            b: byte(4),
        })
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }
}

/// The M2 config. Missing keys use the default values.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// Font families in fallback order. Empty means: the embedded font.
    pub font_family: Vec<String>,
    /// The font size in points.
    pub font_size: f32,
    /// The scrollback limit in lines.
    pub scrollback_limit: usize,
    /// The default text color.
    pub foreground: Color,
    /// The default background color.
    pub background: Color,
    /// Inject shell integration (OSC 133 marks and OSC 7) into new
    /// panes. A config reload changes this only for panes that open
    /// after the reload; panes that already run keep their shell.
    pub shell_integration: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            font_family: Vec::new(),
            font_size: 13.0,
            scrollback_limit: 10_000,
            foreground: Color {
                r: 0xcc,
                g: 0xcc,
                b: 0xcc,
            },
            background: Color {
                r: 0x00,
                g: 0x00,
                b: 0x00,
            },
            shell_integration: true,
        }
    }
}

impl Config {
    /// Applies one `key = value` pair. `line` is the line number in the
    /// source, or 0 for a command-line flag. List keys add a value.
    /// Scalar keys replace the value.
    pub fn apply(&mut self, key: &str, value: &str, line: usize) -> Result<(), ConfigError> {
        let err = |msg: String| ConfigError { line, message: msg };
        match key {
            "font-family" => {
                if value.is_empty() {
                    return Err(err("font-family needs a value".to_string()));
                }
                self.font_family.push(value.to_string());
            }
            "font-size" => {
                let size: f32 = value
                    .parse()
                    .map_err(|_| err(format!("bad font-size \"{value}\": use a number")))?;
                if !(4.0..=200.0).contains(&size) {
                    return Err(err(format!(
                        "bad font-size \"{value}\": use a value from 4 to 200"
                    )));
                }
                self.font_size = size;
            }
            "scrollback-limit" => {
                let limit: usize = value
                    .parse()
                    .map_err(|_| err(format!("bad scrollback-limit \"{value}\": use a number")))?;
                self.scrollback_limit = limit;
            }
            "foreground" => self.foreground = Color::parse(value).map_err(err)?,
            "background" => self.background = Color::parse(value).map_err(err)?,
            "shell-integration" => {
                self.shell_integration = match value {
                    "on" => true,
                    "off" => false,
                    _ => {
                        return Err(err(format!(
                            "bad shell-integration \"{value}\": use on or off"
                        )));
                    }
                };
            }
            INCLUDE_KEY => {
                // The caller resolves includes. See ParseResult::includes.
            }
            _ => return Err(err(format!("unknown key \"{key}\""))),
        }
        Ok(())
    }
}

/// Reads a config file and resolves its includes. Includes are
/// resolved in line order. Files are read at most
/// [`MAX_INCLUDE_DEPTH`] levels deep. Parse errors from all files come
/// back in one list. A missing file is an error with line number 0.
pub fn load(path: &Path) -> (Config, Vec<ConfigError>) {
    let mut config = Config::default();
    let mut errors = Vec::new();
    let mut seen = Vec::new();
    load_into(path, 0, &mut seen, &mut config, &mut errors);
    (config, errors)
}

fn load_into(
    path: &Path,
    depth: usize,
    seen: &mut Vec<PathBuf>,
    config: &mut Config,
    errors: &mut Vec<ConfigError>,
) {
    if depth > MAX_INCLUDE_DEPTH {
        errors.push(ConfigError {
            line: 0,
            message: format!(
                "include depth over {MAX_INCLUDE_DEPTH} at \"{}\"",
                path.display()
            ),
        });
        return;
    }
    if seen.iter().any(|p| p == path) {
        return;
    }
    seen.push(path.to_path_buf());
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) => {
            errors.push(ConfigError {
                line: 0,
                message: format!("cannot read \"{}\": {e}", path.display()),
            });
            return;
        }
    };
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let result = parse(&text);
    errors.extend(result.errors);
    for item in &result.items {
        match item {
            Item::Entry { key, value, line } => {
                if let Err(e) = config.apply(key, value, *line) {
                    errors.push(e);
                }
            }
            Item::Include { path: include, .. } => {
                let child = if include.is_absolute() {
                    include.clone()
                } else {
                    base.join(include)
                };
                load_into(&child, depth + 1, seen, config, errors);
            }
        }
    }
}
