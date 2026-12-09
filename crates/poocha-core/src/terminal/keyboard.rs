pub const KEYBOARD_STACK_SIZE: usize = 8;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum KeyboardSetMode {
    #[default]
    Set,
    Or,
    Clear,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct KittyKeyboard {
    flags: u8,
    stack: [u8; KEYBOARD_STACK_SIZE],
    stack_len: usize,
}

impl KittyKeyboard {
    pub fn flags(&self) -> u8 {
        self.flags
    }

    pub fn push(&mut self, flags: u8) {
        if self.stack_len == KEYBOARD_STACK_SIZE {
            self.stack.copy_within(1.., 0);
            self.stack_len -= 1;
        }
        self.stack[self.stack_len] = self.flags;
        self.stack_len += 1;
        self.flags = flags;
    }

    pub fn set(&mut self, mode: KeyboardSetMode, flags: u8) {
        match mode {
            KeyboardSetMode::Set => self.flags = flags,
            KeyboardSetMode::Or => self.flags |= flags,
            KeyboardSetMode::Clear => self.flags &= !flags,
        }
    }

    pub fn pop(&mut self, count: usize) {
        for _ in 0..count {
            if self.stack_len == 0 {
                break;
            }
            self.stack_len -= 1;
            self.flags = self.stack[self.stack_len];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pushes_and_pops_flags() {
        let mut keyboard = KittyKeyboard::default();
        keyboard.push(3);
        keyboard.push(5);
        assert_eq!(keyboard.flags(), 5);
        keyboard.pop(1);
        assert_eq!(keyboard.flags(), 3);
        keyboard.pop(4);
        assert_eq!(keyboard.flags(), 0);
    }
}
