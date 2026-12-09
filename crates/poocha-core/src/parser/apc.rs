// Copyright (c) 2024 Mitchell Hashimoto, Ghostty contributors
// Copyright (c) 2026 anuanas3252
// SPDX-License-Identifier: MIT
//
// Ported from the APC design in Ghostty src/terminal/apc.zig at commit
// 9ad3c422222e45b32c5f9ab9f4cd32e0e3694ef7.

const MAX_APC_BYTES: usize = 1024 * 1024;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ApcCommand {
    Unsupported(Vec<u8>),
}

#[derive(Clone, Debug, Default)]
pub struct ApcHandler {
    data: Vec<u8>,
    active: bool,
    too_large: bool,
}

impl ApcHandler {
    pub fn start(&mut self) {
        self.data.clear();
        self.active = true;
        self.too_large = false;
    }

    pub fn put(&mut self, byte: u8) {
        if !self.active || self.too_large {
            return;
        }
        if self.data.len() == MAX_APC_BYTES {
            self.data.clear();
            self.too_large = true;
            return;
        }
        self.data.push(byte);
    }

    pub fn end(&mut self) -> Option<ApcCommand> {
        let data = std::mem::take(&mut self.data);
        self.active = false;
        let too_large = self.too_large;
        self.too_large = false;
        (!data.is_empty() && !too_large).then_some(ApcCommand::Unsupported(data))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returns_bounded_apc_data() {
        let mut handler = ApcHandler::default();
        handler.start();
        handler.put(b'G');
        handler.put(b'a');
        assert_eq!(handler.end(), Some(ApcCommand::Unsupported(b"Ga".to_vec())));
        assert_eq!(handler.end(), None);
    }
}
