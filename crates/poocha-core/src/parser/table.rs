// Copyright (c) 2024 Mitchell Hashimoto, Ghostty contributors
// Copyright (c) 2026 anuanas3252
// SPDX-License-Identifier: MIT
//
// Ported from Ghostty src/terminal/parse_table.zig at commit
// 9ad3c422222e45b32c5f9ab9f4cd32e0e3694ef7.

use super::{State, TransitionAction};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Transition {
    pub state: State,
    pub action: TransitionAction,
}

pub const TABLE: [[Transition; State::COUNT]; 256] = build_table();

const fn build_table() -> [[Transition; State::COUNT]; 256] {
    let mut table = [[Transition {
        state: State::Ground,
        action: TransitionAction::None,
    }; State::COUNT]; 256];

    let mut state = 0;
    while state < State::COUNT {
        let mut byte = 0;
        while byte < 256 {
            table[byte][state].state = State::from_index(state);
            byte += 1;
        }
        state += 1;
    }

    let mut source = 0;
    while source < State::COUNT {
        let from = State::from_index(source);
        single(
            &mut table,
            0x18,
            from,
            State::Ground,
            TransitionAction::Execute,
        );
        single(
            &mut table,
            0x1A,
            from,
            State::Ground,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x80,
            0x8F,
            from,
            State::Ground,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x91,
            0x97,
            from,
            State::Ground,
            TransitionAction::Execute,
        );
        single(
            &mut table,
            0x99,
            from,
            State::Ground,
            TransitionAction::Execute,
        );
        single(
            &mut table,
            0x9A,
            from,
            State::Ground,
            TransitionAction::Execute,
        );
        single(
            &mut table,
            0x9C,
            from,
            State::Ground,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x1B,
            from,
            State::Escape,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x98,
            from,
            State::SosPmApcString,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x9E,
            from,
            State::SosPmApcString,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x9F,
            from,
            State::SosPmApcString,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x9B,
            from,
            State::CsiEntry,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x90,
            from,
            State::DcsEntry,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x9D,
            from,
            State::OscString,
            TransitionAction::None,
        );
        source += 1;
    }

    {
        let source = State::Ground;
        single(&mut table, 0x19, source, source, TransitionAction::Execute);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x20,
            0x7F,
            source,
            source,
            TransitionAction::Print,
        );
    }

    {
        let source = State::EscapeIntermediate;
        single(&mut table, 0x19, source, source, TransitionAction::Execute);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x20,
            0x2F,
            source,
            source,
            TransitionAction::Collect,
        );
        single(&mut table, 0x7F, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0x30,
            0x7E,
            source,
            State::Ground,
            TransitionAction::EscDispatch,
        );
    }

    {
        let source = State::SosPmApcString;
        single(&mut table, 0x19, source, source, TransitionAction::ApcPut);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::ApcPut,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::ApcPut,
        );
        range(
            &mut table,
            0x20,
            0x7F,
            source,
            source,
            TransitionAction::ApcPut,
        );
    }

    {
        let source = State::Escape;
        single(&mut table, 0x19, source, source, TransitionAction::Execute);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Execute,
        );
        single(&mut table, 0x7F, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0x30,
            0x4F,
            source,
            State::Ground,
            TransitionAction::EscDispatch,
        );
        range(
            &mut table,
            0x51,
            0x57,
            source,
            State::Ground,
            TransitionAction::EscDispatch,
        );
        range(
            &mut table,
            0x60,
            0x7E,
            source,
            State::Ground,
            TransitionAction::EscDispatch,
        );
        single(
            &mut table,
            0x59,
            source,
            State::Ground,
            TransitionAction::EscDispatch,
        );
        single(
            &mut table,
            0x5A,
            source,
            State::Ground,
            TransitionAction::EscDispatch,
        );
        single(
            &mut table,
            0x5C,
            source,
            State::Ground,
            TransitionAction::EscDispatch,
        );
        range(
            &mut table,
            0x20,
            0x2F,
            source,
            State::EscapeIntermediate,
            TransitionAction::Collect,
        );
        single(
            &mut table,
            0x58,
            source,
            State::SosPmApcString,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x5E,
            source,
            State::SosPmApcString,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x5F,
            source,
            State::SosPmApcString,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x50,
            source,
            State::DcsEntry,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x5B,
            source,
            State::CsiEntry,
            TransitionAction::None,
        );
        single(
            &mut table,
            0x5D,
            source,
            State::OscString,
            TransitionAction::None,
        );
    }

    {
        let source = State::DcsEntry;
        single(&mut table, 0x19, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::Ignore,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Ignore,
        );
        single(&mut table, 0x7F, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0x20,
            0x2F,
            source,
            State::DcsIntermediate,
            TransitionAction::Collect,
        );
        single(
            &mut table,
            0x3A,
            source,
            State::DcsIgnore,
            TransitionAction::None,
        );
        range(
            &mut table,
            0x30,
            0x39,
            source,
            State::DcsParam,
            TransitionAction::Param,
        );
        single(
            &mut table,
            0x3B,
            source,
            State::DcsParam,
            TransitionAction::Param,
        );
        range(
            &mut table,
            0x3C,
            0x3F,
            source,
            State::DcsParam,
            TransitionAction::Collect,
        );
        range(
            &mut table,
            0x40,
            0x7E,
            source,
            State::DcsPassthrough,
            TransitionAction::None,
        );
    }

    {
        let source = State::DcsIntermediate;
        single(&mut table, 0x19, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::Ignore,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Ignore,
        );
        range(
            &mut table,
            0x20,
            0x2F,
            source,
            source,
            TransitionAction::Collect,
        );
        single(&mut table, 0x7F, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0x30,
            0x3F,
            source,
            State::DcsIgnore,
            TransitionAction::None,
        );
        range(
            &mut table,
            0x40,
            0x7E,
            source,
            State::DcsPassthrough,
            TransitionAction::None,
        );
    }

    {
        let source = State::DcsIgnore;
        single(&mut table, 0x19, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::Ignore,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Ignore,
        );
        range(
            &mut table,
            0x80,
            0xFF,
            source,
            source,
            TransitionAction::Ignore,
        );
    }

    {
        let source = State::DcsParam;
        single(&mut table, 0x19, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::Ignore,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Ignore,
        );
        range(
            &mut table,
            0x30,
            0x39,
            source,
            source,
            TransitionAction::Param,
        );
        single(&mut table, 0x3B, source, source, TransitionAction::Param);
        single(&mut table, 0x7F, source, source, TransitionAction::Ignore);
        single(
            &mut table,
            0x3A,
            source,
            State::DcsIgnore,
            TransitionAction::None,
        );
        range(
            &mut table,
            0x3C,
            0x3F,
            source,
            State::DcsIgnore,
            TransitionAction::None,
        );
        range(
            &mut table,
            0x20,
            0x2F,
            source,
            State::DcsIntermediate,
            TransitionAction::Collect,
        );
        range(
            &mut table,
            0x40,
            0x7E,
            source,
            State::DcsPassthrough,
            TransitionAction::None,
        );
    }

    {
        let source = State::DcsPassthrough;
        single(&mut table, 0x19, source, source, TransitionAction::Put);
        range(&mut table, 0, 0x17, source, source, TransitionAction::Put);
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Put,
        );
        range(
            &mut table,
            0x20,
            0x7E,
            source,
            source,
            TransitionAction::Put,
        );
        single(&mut table, 0x7F, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0x80,
            0xFF,
            source,
            source,
            TransitionAction::Put,
        );
    }

    {
        let source = State::CsiParam;
        single(&mut table, 0x19, source, source, TransitionAction::Execute);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x30,
            0x39,
            source,
            source,
            TransitionAction::Param,
        );
        single(&mut table, 0x3A, source, source, TransitionAction::Param);
        single(&mut table, 0x3B, source, source, TransitionAction::Param);
        single(&mut table, 0x7F, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0x40,
            0x7E,
            source,
            State::Ground,
            TransitionAction::CsiDispatch,
        );
        range(
            &mut table,
            0x3C,
            0x3F,
            source,
            State::CsiIgnore,
            TransitionAction::None,
        );
        range(
            &mut table,
            0x20,
            0x2F,
            source,
            State::CsiIntermediate,
            TransitionAction::Collect,
        );
    }

    {
        let source = State::CsiIgnore;
        single(&mut table, 0x19, source, source, TransitionAction::Execute);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x20,
            0x3F,
            source,
            source,
            TransitionAction::Ignore,
        );
        single(&mut table, 0x7F, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0x40,
            0x7E,
            source,
            State::Ground,
            TransitionAction::None,
        );
    }

    {
        let source = State::CsiIntermediate;
        single(&mut table, 0x19, source, source, TransitionAction::Execute);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x20,
            0x2F,
            source,
            source,
            TransitionAction::Collect,
        );
        single(&mut table, 0x7F, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0x40,
            0x7E,
            source,
            State::Ground,
            TransitionAction::CsiDispatch,
        );
        range(
            &mut table,
            0x30,
            0x3F,
            source,
            State::CsiIgnore,
            TransitionAction::None,
        );
    }

    {
        let source = State::CsiEntry;
        single(&mut table, 0x19, source, source, TransitionAction::Execute);
        range(
            &mut table,
            0,
            0x17,
            source,
            source,
            TransitionAction::Execute,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Execute,
        );
        single(&mut table, 0x7F, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0x40,
            0x7E,
            source,
            State::Ground,
            TransitionAction::CsiDispatch,
        );
        single(
            &mut table,
            0x3A,
            source,
            State::CsiIgnore,
            TransitionAction::None,
        );
        range(
            &mut table,
            0x20,
            0x2F,
            source,
            State::CsiIntermediate,
            TransitionAction::Collect,
        );
        range(
            &mut table,
            0x30,
            0x39,
            source,
            State::CsiParam,
            TransitionAction::Param,
        );
        single(
            &mut table,
            0x3B,
            source,
            State::CsiParam,
            TransitionAction::Param,
        );
        range(
            &mut table,
            0x3C,
            0x3F,
            source,
            State::CsiParam,
            TransitionAction::Collect,
        );
    }

    {
        let source = State::OscString;
        single(&mut table, 0x19, source, source, TransitionAction::Ignore);
        range(
            &mut table,
            0,
            0x06,
            source,
            source,
            TransitionAction::Ignore,
        );
        range(
            &mut table,
            0x08,
            0x17,
            source,
            source,
            TransitionAction::Ignore,
        );
        range(
            &mut table,
            0x1C,
            0x1F,
            source,
            source,
            TransitionAction::Ignore,
        );
        range(
            &mut table,
            0x20,
            0xFF,
            source,
            source,
            TransitionAction::OscPut,
        );
        single(
            &mut table,
            0x07,
            source,
            State::Ground,
            TransitionAction::None,
        );
    }

    table
}

const fn single(
    table: &mut [[Transition; State::COUNT]; 256],
    byte: u8,
    from: State,
    to: State,
    action: TransitionAction,
) {
    table[byte as usize][from as usize] = Transition { state: to, action };
}

const fn range(
    table: &mut [[Transition; State::COUNT]; 256],
    start: u8,
    end: u8,
    from: State,
    to: State,
    action: TransitionAction,
) {
    let mut byte = start;
    loop {
        single(table, byte, from, to, action);
        if byte == end {
            break;
        }
        byte += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dcs_passthrough_keeps_high_bytes_as_data() {
        for row in TABLE.iter().skip(0x80) {
            let entry = row[State::DcsPassthrough as usize];
            assert_eq!(entry.state, State::DcsPassthrough);
            assert_eq!(entry.action, TransitionAction::Put);
        }
    }

    #[test]
    fn dcs_ignore_drops_high_bytes() {
        for row in TABLE.iter().skip(0x80) {
            let entry = row[State::DcsIgnore as usize];
            assert_eq!(entry.state, State::DcsIgnore);
            assert_eq!(entry.action, TransitionAction::Ignore);
        }
    }

    #[test]
    fn dcs_passthrough_exits_on_escape_and_abort_controls() {
        assert_eq!(
            TABLE[0x1B][State::DcsPassthrough as usize].state,
            State::Escape
        );
        assert_eq!(
            TABLE[0x18][State::DcsPassthrough as usize].state,
            State::Ground
        );
        assert_eq!(
            TABLE[0x1A][State::DcsPassthrough as usize].state,
            State::Ground
        );
    }
}
