// Copyright (c) 2024 Mitchell Hashimoto, Ghostty contributors
// Copyright (c) 2026 anuanas3252
// SPDX-License-Identifier: MIT
//
// Ported from Ghostty src/terminal/Parser.zig at commit
// 9ad3c422222e45b32c5f9ab9f4cd32e0e3694ef7.

pub mod apc;
pub mod dcs;
pub mod osc;
mod table;
pub mod utf8;

pub use apc::{ApcCommand, ApcHandler};
pub use dcs::{DcsCommand, DcsHandler};
pub use osc::{
    ClipboardData, Hyperlink, OscCommand, OscParser, SemanticAction, SemanticPrompt, Terminator,
};
pub use utf8::Utf8Decoder;

pub const MAX_INTERMEDIATE: usize = 4;
pub const MAX_PARAMS: usize = 24;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum State {
    #[default]
    Ground,
    Escape,
    EscapeIntermediate,
    CsiEntry,
    CsiIntermediate,
    CsiParam,
    CsiIgnore,
    DcsEntry,
    DcsParam,
    DcsIntermediate,
    DcsPassthrough,
    DcsIgnore,
    OscString,
    SosPmApcString,
}

impl State {
    pub const COUNT: usize = 14;

    pub const fn from_index(index: usize) -> Self {
        match index {
            0 => Self::Ground,
            1 => Self::Escape,
            2 => Self::EscapeIntermediate,
            3 => Self::CsiEntry,
            4 => Self::CsiIntermediate,
            5 => Self::CsiParam,
            6 => Self::CsiIgnore,
            7 => Self::DcsEntry,
            8 => Self::DcsParam,
            9 => Self::DcsIntermediate,
            10 => Self::DcsPassthrough,
            11 => Self::DcsIgnore,
            12 => Self::OscString,
            13 => Self::SosPmApcString,
            _ => Self::Ground,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransitionAction {
    None,
    Ignore,
    Print,
    Execute,
    Collect,
    Param,
    EscDispatch,
    CsiDispatch,
    Put,
    OscPut,
    ApcPut,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
    Print(char),
    Execute(u8),
    Csi(Csi),
    Esc(Esc),
    Osc(OscCommand),
    DcsHook(Dcs),
    DcsPut(u8),
    DcsUnhook,
    ApcStart,
    ApcPut(u8),
    ApcEnd,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Csi {
    intermediates: [u8; MAX_INTERMEDIATE],
    intermediates_len: usize,
    params: [u16; MAX_PARAMS],
    params_len: usize,
    colon_mask: u32,
    pub final_byte: u8,
}

impl Csi {
    pub fn intermediates(&self) -> &[u8] {
        &self.intermediates[..self.intermediates_len]
    }

    pub fn params(&self) -> &[u16] {
        &self.params[..self.params_len]
    }

    pub fn has_colon_after(&self, index: usize) -> bool {
        index < MAX_PARAMS && (self.colon_mask & (1 << index)) != 0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Esc {
    intermediates: [u8; MAX_INTERMEDIATE],
    intermediates_len: usize,
    pub final_byte: u8,
}

impl Esc {
    pub fn intermediates(&self) -> &[u8] {
        &self.intermediates[..self.intermediates_len]
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Dcs {
    intermediates: [u8; MAX_INTERMEDIATE],
    intermediates_len: usize,
    params: [u16; MAX_PARAMS],
    params_len: usize,
    pub final_byte: u8,
}

impl Dcs {
    pub fn new(intermediates: &[u8], params: &[u16], final_byte: u8) -> Self {
        let mut result = Self {
            intermediates: [0; MAX_INTERMEDIATE],
            intermediates_len: intermediates.len().min(MAX_INTERMEDIATE),
            params: [0; MAX_PARAMS],
            params_len: params.len().min(MAX_PARAMS),
            final_byte,
        };
        result.intermediates[..result.intermediates_len]
            .copy_from_slice(&intermediates[..result.intermediates_len]);
        result.params[..result.params_len].copy_from_slice(&params[..result.params_len]);
        result
    }

    pub fn intermediates(&self) -> &[u8] {
        &self.intermediates[..self.intermediates_len]
    }

    pub fn params(&self) -> &[u16] {
        &self.params[..self.params_len]
    }
}

#[derive(Debug)]
pub struct ActionList {
    actions: [Option<Action>; 4],
    len: usize,
}

impl ActionList {
    fn new() -> Self {
        Self {
            actions: [const { None }; 4],
            len: 0,
        }
    }

    fn push(&mut self, action: Action) {
        if self.len < self.actions.len() {
            self.actions[self.len] = Some(action);
            self.len += 1;
        }
    }

    pub fn as_slice(&self) -> &[Option<Action>] {
        &self.actions[..self.len]
    }

    pub fn into_vec(self) -> Vec<Action> {
        self.actions.into_iter().take(self.len).flatten().collect()
    }
}

#[derive(Clone, Debug, Default)]
pub struct Parser {
    state: State,
    intermediates: [u8; MAX_INTERMEDIATE],
    intermediates_len: usize,
    params: [u16; MAX_PARAMS],
    params_len: usize,
    colon_mask: u32,
    param_acc: u16,
    param_acc_digits: usize,
    osc_parser: OscParser,
    utf8: Utf8Decoder,
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn next(&mut self, byte: u8) -> ActionList {
        let mut actions = ActionList::new();
        if self.state == State::Ground && byte >= 0x80 {
            let decoded = self.utf8.next(byte);
            if let Some(codepoint) = decoded.codepoint {
                actions.push(Action::Print(codepoint));
            }
            if decoded.consumed {
                return actions;
            }
            let retried = self.utf8.next(byte);
            if let Some(codepoint) = retried.codepoint {
                actions.push(Action::Print(codepoint));
            }
            return actions;
        }
        self.next_control(byte, actions)
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Action> {
        let mut result = Vec::new();
        for &byte in bytes {
            result.extend(self.next(byte).into_vec());
        }
        result
    }

    fn next_control(&mut self, byte: u8, mut actions: ActionList) -> ActionList {
        let transition = table::TABLE[byte as usize][self.state as usize];
        let old_state = self.state;
        let next_state = transition.state;

        if old_state != next_state {
            match old_state {
                State::OscString => {
                    let terminator = if byte == 0x07 {
                        Terminator::Bell
                    } else {
                        Terminator::StringTerminator
                    };
                    if let Some(command) = self.osc_parser.end(terminator) {
                        actions.push(Action::Osc(command));
                    }
                }
                State::DcsPassthrough => actions.push(Action::DcsUnhook),
                State::SosPmApcString => actions.push(Action::ApcEnd),
                _ => {}
            }
        }

        self.do_transition_action(transition.action, byte, &mut actions);

        if old_state != next_state {
            match next_state {
                State::Escape | State::DcsEntry | State::CsiEntry => self.clear_sequence(),
                State::OscString => self.osc_parser.reset(),
                State::DcsPassthrough => {
                    self.finish_param();
                    let header = Dcs {
                        intermediates: self.intermediates,
                        intermediates_len: self.intermediates_len,
                        params: self.params,
                        params_len: self.params_len,
                        final_byte: byte,
                    };
                    actions.push(Action::DcsHook(header));
                }
                State::SosPmApcString => actions.push(Action::ApcStart),
                _ => {}
            }
        }

        self.state = next_state;
        if self.state != State::Ground {
            self.utf8.reset();
        }
        actions
    }

    fn do_transition_action(
        &mut self,
        transition: TransitionAction,
        byte: u8,
        actions: &mut ActionList,
    ) {
        match transition {
            TransitionAction::None | TransitionAction::Ignore => {}
            TransitionAction::Print => {
                if byte < 0x80 {
                    actions.push(Action::Print(char::from(byte)));
                }
            }
            TransitionAction::Execute => actions.push(Action::Execute(byte)),
            TransitionAction::Collect => self.collect(byte),
            TransitionAction::Param => self.param(byte),
            TransitionAction::EscDispatch => {
                actions.push(Action::Esc(Esc {
                    intermediates: self.intermediates,
                    intermediates_len: self.intermediates_len,
                    final_byte: byte,
                }));
            }
            TransitionAction::CsiDispatch => {
                if self.params_len < MAX_PARAMS {
                    self.finish_param();
                    let csi = Csi {
                        intermediates: self.intermediates,
                        intermediates_len: self.intermediates_len,
                        params: self.params,
                        params_len: self.params_len,
                        colon_mask: self.colon_mask,
                        final_byte: byte,
                    };
                    if byte == b'm' || self.colon_mask == 0 {
                        actions.push(Action::Csi(csi));
                    }
                }
            }
            TransitionAction::Put => actions.push(Action::DcsPut(byte)),
            TransitionAction::OscPut => self.osc_parser.put(byte),
            TransitionAction::ApcPut => actions.push(Action::ApcPut(byte)),
        }
    }

    fn collect(&mut self, byte: u8) {
        if self.intermediates_len < MAX_INTERMEDIATE {
            self.intermediates[self.intermediates_len] = byte;
            self.intermediates_len += 1;
        }
    }

    fn param(&mut self, byte: u8) {
        if byte == b';' || byte == b':' {
            self.finish_param();
            if byte == b':' && self.params_len > 0 {
                self.colon_mask |= 1 << (self.params_len - 1);
            }
            return;
        }
        if byte.is_ascii_digit() {
            self.param_acc = self
                .param_acc
                .saturating_mul(10)
                .saturating_add(u16::from(byte - b'0'));
            self.param_acc_digits = self.param_acc_digits.saturating_add(1);
        }
    }

    fn finish_param(&mut self) {
        if self.params_len >= MAX_PARAMS {
            return;
        }
        if self.param_acc_digits > 0 || self.param_acc > 0 {
            self.params[self.params_len] = self.param_acc;
            self.params_len += 1;
        } else if self.params_len == 0 && self.colon_mask == 0 {
            self.params[self.params_len] = 0;
        }
        self.param_acc = 0;
        self.param_acc_digits = 0;
    }

    fn clear_sequence(&mut self) {
        self.intermediates_len = 0;
        self.params_len = 0;
        self.colon_mask = 0;
        self.param_acc = 0;
        self.param_acc_digits = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(parser: &mut Parser, bytes: &[u8]) -> Vec<Action> {
        parser.feed(bytes)
    }

    #[test]
    fn prints_ascii_and_executes_controls() {
        let mut parser = Parser::new();
        assert_eq!(
            feed(&mut parser, b"a\x19"),
            vec![Action::Print('a'), Action::Execute(0x19)]
        );
    }

    #[test]
    fn decodes_utf8_across_chunks() {
        let mut parser = Parser::new();
        assert_eq!(
            feed(&mut parser, &"😄".as_bytes()[..2]),
            Vec::<Action>::new()
        );
        assert_eq!(
            feed(&mut parser, &"😄".as_bytes()[2..]),
            vec![Action::Print('😄')]
        );
    }

    #[test]
    fn replaces_invalid_utf8() {
        let mut parser = Parser::new();
        let actions = feed(&mut parser, &[0xED, 0xA0, 0x80]);
        assert_eq!(
            actions,
            vec![
                Action::Print(char::REPLACEMENT_CHARACTER),
                Action::Print(char::REPLACEMENT_CHARACTER),
                Action::Print(char::REPLACEMENT_CHARACTER)
            ]
        );
    }

    #[test]
    fn parses_escape_with_intermediate() {
        let mut parser = Parser::new();
        let actions = feed(&mut parser, b"\x1b(B");
        assert_eq!(actions.len(), 1);
        let Action::Esc(esc) = &actions[0] else {
            panic!("expected an ESC action");
        };
        assert_eq!(esc.intermediates(), b"(");
        assert_eq!(esc.final_byte, b'B');
    }

    #[test]
    fn parses_csi_params() {
        let mut parser = Parser::new();
        let actions = feed(&mut parser, b"\x1b[1;4H");
        let Action::Csi(csi) = &actions[0] else {
            panic!("expected a CSI action");
        };
        assert_eq!(csi.params(), &[1, 4]);
        assert_eq!(csi.final_byte, b'H');
    }

    #[test]
    fn parses_colon_sgr_params() {
        let mut parser = Parser::new();
        let actions = feed(&mut parser, b"\x1b[38:2:1:2:3m");
        let Action::Csi(csi) = &actions[0] else {
            panic!("expected a CSI action");
        };
        assert_eq!(csi.params(), &[38, 2, 1, 2, 3]);
        assert!(csi.has_colon_after(0));
        assert!(csi.has_colon_after(1));
    }

    #[test]
    fn parses_csi_private_intermediate_and_params() {
        let mut parser = Parser::new();
        let actions = feed(&mut parser, b"\x1b[=1;2u");
        let Action::Csi(csi) = &actions[0] else {
            panic!("expected a CSI action");
        };
        assert_eq!(csi.intermediates(), b"=");
        assert_eq!(csi.params(), &[1, 2]);
        assert_eq!(csi.final_byte, b'u');
    }

    #[test]
    fn rejects_colon_params_outside_sgr() {
        let mut parser = Parser::new();
        assert_eq!(feed(&mut parser, b"\x1b[1:2H"), Vec::<Action>::new());
    }

    #[test]
    fn parses_split_osc_hyperlink() {
        let mut parser = Parser::new();
        assert_eq!(feed(&mut parser, b"\x1b]8;id=x"), Vec::<Action>::new());
        let actions = feed(&mut parser, b";https://example.com\x07");
        assert_eq!(actions.len(), 1);
        let Action::Osc(OscCommand::Hyperlink(link)) = &actions[0] else {
            panic!("expected a hyperlink");
        };
        assert_eq!(link.id.as_deref(), Some("x"));
        assert_eq!(link.uri.as_deref(), Some("https://example.com"));
    }

    #[test]
    fn parses_dcs_with_high_byte_payload() {
        let mut parser = Parser::new();
        let actions = feed(&mut parser, b"\x1bP+q\x80\x9c\x1b\\");
        assert!(matches!(actions[0], Action::DcsHook(_)));
        assert!(matches!(actions[1], Action::DcsPut(0x80)));
        assert!(matches!(actions[2], Action::DcsPut(0x9C)));
        assert!(matches!(actions[3], Action::DcsUnhook));
    }

    #[test]
    fn parses_apc_events() {
        let mut parser = Parser::new();
        let actions = feed(&mut parser, b"\x1b_Gdata\x1b\\");
        assert!(matches!(actions[0], Action::ApcStart));
        assert!(
            actions[1..actions.len() - 2]
                .iter()
                .all(|action| matches!(action, Action::ApcPut(_)))
        );
        assert!(matches!(actions[actions.len() - 2], Action::ApcEnd));
    }

    #[test]
    fn handles_aborted_sequence() {
        let mut parser = Parser::new();
        let actions = feed(&mut parser, b"\x1b[31\x18ok");
        assert!(actions.contains(&Action::Execute(0x18)));
        assert!(actions.contains(&Action::Print('o')));
        assert!(actions.contains(&Action::Print('k')));
    }

    #[test]
    fn limits_csi_params() {
        let mut parser = Parser::new();
        let mut input = b"\x1b[".to_vec();
        for _ in 0..25 {
            input.extend_from_slice(b"1;");
        }
        input.push(b'm');
        let actions = feed(&mut parser, &input);
        assert!(actions.is_empty());
    }
}
