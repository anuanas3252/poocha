// Copyright (c) 2024 Mitchell Hashimoto, Ghostty contributors
// Copyright (c) 2026 anuanas3252
// SPDX-License-Identifier: MIT
//
// Ported from Ghostty src/terminal/UTF8Decoder.zig at commit
// 9ad3c422222e45b32c5f9ab9f4cd32e0e3694ef7.

#[derive(Clone, Copy, Debug, Default)]
pub struct Utf8Decoder {
    accumulator: u32,
    state: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Decoded {
    pub codepoint: Option<char>,
    pub consumed: bool,
}

const ACCEPT: u8 = 0;
const REJECT: u8 = 12;

const CLASSES: [u8; 256] = build_classes();
const TRANSITIONS: [u8; 108] = [
    0, 12, 24, 36, 60, 96, 84, 12, 12, 12, 48, 72, 12, 12, 12, 12, 12, 12, 12, 12, 12, 12, 12, 12,
    12, 0, 12, 12, 12, 12, 12, 0, 12, 0, 12, 12, 12, 24, 12, 12, 12, 12, 12, 24, 12, 24, 12, 12,
    12, 12, 12, 12, 12, 12, 12, 24, 12, 12, 12, 12, 12, 24, 12, 12, 12, 12, 12, 12, 12, 24, 12, 12,
    12, 12, 12, 12, 12, 12, 12, 36, 12, 36, 12, 12, 12, 36, 12, 12, 12, 12, 12, 36, 12, 36, 12, 12,
    12, 36, 12, 12, 12, 12, 12, 12, 12, 12, 12, 12,
];

const fn build_classes() -> [u8; 256] {
    let mut classes = [0; 256];
    let mut i = 0x80;
    while i <= 0x8F {
        classes[i] = 1;
        i += 1;
    }
    i = 0x90;
    while i <= 0x9F {
        classes[i] = 9;
        i += 1;
    }
    i = 0xA0;
    while i <= 0xBF {
        classes[i] = 7;
        i += 1;
    }
    i = 0xC0;
    while i <= 0xC1 {
        classes[i] = 8;
        i += 1;
    }
    i = 0xC2;
    while i <= 0xDF {
        classes[i] = 2;
        i += 1;
    }
    classes[0xE0] = 10;
    i = 0xE1;
    while i <= 0xEC {
        classes[i] = 3;
        i += 1;
    }
    classes[0xED] = 4;
    classes[0xEE] = 3;
    classes[0xEF] = 3;
    classes[0xF0] = 11;
    i = 0xF1;
    while i <= 0xF3 {
        classes[i] = 6;
        i += 1;
    }
    classes[0xF4] = 5;
    i = 0xF5;
    while i <= 0xFF {
        classes[i] = 8;
        i += 1;
    }
    classes
}

impl Utf8Decoder {
    pub fn next(&mut self, byte: u8) -> Decoded {
        let class = CLASSES[byte as usize];
        let initial_state = self.state;

        if self.state != ACCEPT {
            self.accumulator = (self.accumulator << 6) | u32::from(byte & 0x3F);
        } else {
            self.accumulator = if class >= 8 {
                0
            } else {
                u32::from((0xFFu8 >> class) & byte)
            };
        }

        self.state = TRANSITIONS[usize::from(self.state) + usize::from(class)];

        if self.state == ACCEPT {
            let value = self.accumulator;
            self.accumulator = 0;
            Decoded {
                codepoint: char::from_u32(value),
                consumed: true,
            }
        } else if self.state == REJECT {
            self.accumulator = 0;
            self.state = ACCEPT;
            Decoded {
                codepoint: Some(char::REPLACEMENT_CHARACTER),
                consumed: initial_state == ACCEPT,
            }
        } else {
            Decoded {
                codepoint: None,
                consumed: true,
            }
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8]) -> Vec<char> {
        let mut decoder = Utf8Decoder::default();
        let mut result = Vec::new();
        for &byte in bytes {
            loop {
                let decoded = decoder.next(byte);
                if let Some(codepoint) = decoded.codepoint {
                    result.push(codepoint);
                }
                if decoded.consumed {
                    break;
                }
            }
        }
        result
    }

    #[test]
    fn decodes_valid_utf8() {
        assert_eq!(
            decode("Hello 😄✤ÁA".as_bytes()),
            "Hello 😄✤ÁA".chars().collect::<Vec<_>>()
        );
    }

    #[test]
    fn replaces_invalid_utf8() {
        assert_eq!(
            decode(&[0xF0, 0x9F, 0xF0, 0x9F, 0x98, 0x84, 0xED, 0xA0, 0x80]),
            vec!['\u{FFFD}', '\u{1F604}', '\u{FFFD}', '\u{FFFD}', '\u{FFFD}']
        );
    }

    #[test]
    fn handles_split_sequences() {
        assert_eq!(decode(&[0xE2]), Vec::<char>::new());
        assert_eq!(decode("✤".as_bytes()), vec!['✤']);
    }
}
