// Copyright (c) 2024 Mitchell Hashimoto, Ghostty contributors
// Copyright (c) 2026 anuanas3252
// SPDX-License-Identifier: MIT
//
// Ported from the OSC design in Ghostty src/terminal/osc.zig at commit
// 9ad3c422222e45b32c5f9ab9f4cd32e0e3694ef7.

const MAX_OSC_BYTES: usize = 64 * 1024;
const MAX_UNKNOWN_BYTES: usize = 4 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum OscCommand {
    ChangeTitle(String),
    WorkingDirectory(String),
    Hyperlink(Hyperlink),
    Progress { state: i32, value: i32 },
    PointerShape(Option<String>),
    Clipboard { target: String, data: ClipboardData },
    SemanticPrompt(SemanticPrompt),
    Color { number: u16, payload: String },
    KittyColor(String),
    Unknown { number: u16, payload: String },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hyperlink {
    pub id: Option<String>,
    pub uri: Option<String>,
}

/// The payload of an OSC 52 command. `Set` holds the base64 data.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ClipboardData {
    Set(String),
    Query,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SemanticAction {
    PromptStart,
    InputStart,
    OutputStart,
    CommandEnd,
    FreshLine,
    NewCommand,
    PromptLineStart,
    InputLineStart,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SemanticPrompt {
    pub action: SemanticAction,
    pub options: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Terminator {
    Bell,
    StringTerminator,
}

#[derive(Clone, Debug, Default)]
pub struct OscParser {
    data: Vec<u8>,
    too_large: bool,
}

impl OscParser {
    pub fn reset(&mut self) {
        self.data.clear();
        self.too_large = false;
    }

    pub fn put(&mut self, byte: u8) {
        if self.too_large {
            return;
        }
        if self.data.len() == MAX_OSC_BYTES {
            self.data.clear();
            self.too_large = true;
            return;
        }
        self.data.push(byte);
    }

    pub fn end(&mut self, terminator: Terminator) -> Option<OscCommand> {
        let data = std::mem::take(&mut self.data);
        let too_large = self.too_large;
        self.too_large = false;
        let _ = terminator;
        if data.is_empty() || too_large {
            return None;
        }
        parse(&data)
    }
}

fn parse(data: &[u8]) -> Option<OscCommand> {
    let split = data.iter().position(|&byte| byte == b';');
    let (number_bytes, payload) = match split {
        Some(index) => (&data[..index], &data[index + 1..]),
        None => (data, &[][..]),
    };
    if number_bytes.is_empty() || number_bytes.len() > 5 {
        return None;
    }
    let mut number = 0u16;
    for &byte in number_bytes {
        if !byte.is_ascii_digit() {
            return None;
        }
        number = number
            .checked_mul(10)?
            .checked_add(u16::from(byte - b'0'))?;
    }

    // OSC 52 has the form "52 ; target ; data". Split its payload
    // before the main match.
    let (target, data) = if number == 52 {
        match payload.iter().position(|&byte| byte == b';') {
            Some(index) => (&payload[..index], &payload[index + 1..]),
            None => (payload, &[][..]),
        }
    } else {
        (&[][..], &[][..])
    };

    match number {
        0..=2 => Some(OscCommand::ChangeTitle(text(payload))),
        7 => Some(OscCommand::WorkingDirectory(text(payload))),
        8 => Some(OscCommand::Hyperlink(parse_hyperlink(payload))),
        9 => parse_osc9(payload),
        21 => Some(OscCommand::KittyColor(text(payload))),
        22 => Some(OscCommand::PointerShape(if payload.is_empty() {
            None
        } else {
            Some(text(payload))
        })),
        52 => Some(OscCommand::Clipboard {
            target: text(target),
            data: if data == b"?" {
                ClipboardData::Query
            } else {
                ClipboardData::Set(text(data))
            },
        }),
        133 => parse_semantic_prompt(payload),
        4 | 5 | 10..=19 | 104 | 105 | 110..=119 => Some(OscCommand::Color {
            number,
            payload: text(payload),
        }),
        _ => Some(OscCommand::Unknown {
            number,
            payload: text(&payload[..payload.len().min(MAX_UNKNOWN_BYTES)]),
        }),
    }
}

fn parse_hyperlink(payload: &[u8]) -> Hyperlink {
    let parts: Vec<&[u8]> = payload.splitn(2, |&byte| byte == b';').collect();
    if parts.len() < 2 {
        return Hyperlink {
            id: None,
            uri: None,
        };
    }
    let id = parts[0]
        .split(|&byte| byte == b':')
        .find_map(|part| part.strip_prefix(b"id=").map(text));
    let uri = if parts[1].is_empty() {
        None
    } else {
        Some(text(parts[1]))
    };
    Hyperlink { id, uri }
}

fn parse_osc9(payload: &[u8]) -> Option<OscCommand> {
    let mut parts = payload.split(|&byte| byte == b';');
    let subcommand = parse_i32(parts.next()?)?;
    if subcommand != 4 {
        return Some(OscCommand::Unknown {
            number: 9,
            payload: text(payload),
        });
    }
    Some(OscCommand::Progress {
        state: parse_i32(parts.next()?)?,
        value: parts.next().and_then(parse_i32).unwrap_or(0),
    })
}

fn parse_semantic_prompt(payload: &[u8]) -> Option<OscCommand> {
    let (&action_byte, options) = payload.split_first()?;
    let action = match action_byte {
        b'A' => SemanticAction::PromptStart,
        b'B' => SemanticAction::InputStart,
        b'C' => SemanticAction::OutputStart,
        b'D' => SemanticAction::CommandEnd,
        b'L' => SemanticAction::FreshLine,
        b'N' => SemanticAction::NewCommand,
        b'P' => SemanticAction::PromptLineStart,
        b'I' => SemanticAction::InputLineStart,
        _ => return None,
    };
    let options = options.strip_prefix(b";").map_or_else(String::new, text);
    Some(OscCommand::SemanticPrompt(SemanticPrompt {
        action,
        options,
    }))
}

fn parse_i32(bytes: &[u8]) -> Option<i32> {
    text(bytes).parse().ok()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn semantic_option<'a>(options: &'a str, name: &str) -> Option<&'a str> {
    options.split(';').find_map(|part| {
        let (key, value) = part.split_once('=')?;
        (key == name).then_some(value)
    })
}

pub fn percent_decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'%' {
            output.push(bytes[index]);
            index += 1;
            continue;
        }
        if index + 2 >= bytes.len() {
            return None;
        }
        let high = hex(bytes[index + 1])?;
        let low = hex(bytes[index + 2])?;
        output.push((high << 4) | low);
        index += 3;
    }
    Some(String::from_utf8_lossy(&output).into_owned())
}

const fn hex(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_text(value: &str) -> OscCommand {
        let mut parser = OscParser::default();
        parser.reset();
        for byte in value.as_bytes() {
            parser.put(*byte);
        }
        parser.end(Terminator::Bell).unwrap()
    }

    #[test]
    fn parses_hyperlink_start_and_end() {
        assert_eq!(
            parse_text("8;id=one:target;https://example.com"),
            OscCommand::Hyperlink(Hyperlink {
                id: Some("one".into()),
                uri: Some("https://example.com".into()),
            })
        );
        assert_eq!(
            parse_text("8;;"),
            OscCommand::Hyperlink(Hyperlink {
                id: None,
                uri: None,
            })
        );
    }

    #[test]
    fn parses_semantic_prompt() {
        let OscCommand::SemanticPrompt(prompt) = parse_text("133;C;cmdline=ls%20-la") else {
            panic!("expected a semantic prompt");
        };
        assert_eq!(prompt.action, SemanticAction::OutputStart);
        assert_eq!(
            semantic_option(&prompt.options, "cmdline"),
            Some("ls%20-la")
        );
        assert_eq!(percent_decode("ls%20-la"), Some("ls -la".into()));
    }

    #[test]
    fn parses_progress() {
        assert_eq!(
            parse_text("9;4;1;42"),
            OscCommand::Progress {
                state: 1,
                value: 42
            }
        );
    }

    #[test]
    fn bounds_unknown_payloads() {
        let value = format!("999;{}", "x".repeat(MAX_UNKNOWN_BYTES + 10));
        let OscCommand::Unknown { payload, .. } = parse_text(&value) else {
            panic!("expected an unknown command");
        };
        assert_eq!(payload.len(), MAX_UNKNOWN_BYTES);
    }
}
