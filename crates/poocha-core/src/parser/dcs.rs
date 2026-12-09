// Copyright (c) 2024 Mitchell Hashimoto, Ghostty contributors
// Copyright (c) 2026 anuanas3252
// SPDX-License-Identifier: MIT
//
// Ported from the DCS design in Ghostty src/terminal/dcs.zig at commit
// 9ad3c422222e45b32c5f9ab9f4cd32e0e3694ef7.

use super::Dcs;

const MAX_DCS_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DcsCommand {
    XtGetTcap(Vec<u8>),
    DecRqss(Vec<u8>),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum State {
    Inactive,
    XtGetTcap,
    DecRqss,
    Ignore,
}

#[derive(Clone, Debug)]
pub struct DcsHandler {
    state: State,
    data: Vec<u8>,
}

impl Default for DcsHandler {
    fn default() -> Self {
        Self {
            state: State::Inactive,
            data: Vec::new(),
        }
    }
}

impl DcsHandler {
    pub fn hook(&mut self, header: &Dcs) {
        self.data.clear();
        self.state = match (header.intermediates(), header.final_byte) {
            (b"+", b'q') => State::XtGetTcap,
            (b"$", b'q') => State::DecRqss,
            _ => State::Ignore,
        };
    }

    pub fn put(&mut self, byte: u8) {
        if matches!(self.state, State::Inactive | State::Ignore) {
            return;
        }
        if self.data.len() == MAX_DCS_BYTES {
            self.data.clear();
            self.state = State::Ignore;
            return;
        }
        self.data.push(byte);
    }

    pub fn unhook(&mut self) -> Option<DcsCommand> {
        let state = self.state;
        let data = std::mem::take(&mut self.data);
        self.state = State::Inactive;
        match state {
            State::XtGetTcap => Some(DcsCommand::XtGetTcap(data)),
            State::DecRqss => Some(DcsCommand::DecRqss(data)),
            State::Inactive | State::Ignore => None,
        }
    }

    pub fn is_active(&self) -> bool {
        self.state != State::Inactive
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_xtgettcap() {
        let mut handler = DcsHandler::default();
        let header = Dcs::new(b"+", &[], b'q');
        handler.hook(&header);
        handler.put(b'S');
        handler.put(b'T');
        assert_eq!(
            handler.unhook(),
            Some(DcsCommand::XtGetTcap(b"ST".to_vec()))
        );
        assert!(!handler.is_active());
    }

    #[test]
    fn ignores_unknown_headers() {
        let mut handler = DcsHandler::default();
        let header = Dcs::new(&[], &[], b'p');
        handler.hook(&header);
        handler.put(b'x');
        assert_eq!(handler.unhook(), None);
    }
}
