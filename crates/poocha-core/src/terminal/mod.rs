use std::collections::HashMap;

pub mod block;
pub mod cell;
pub mod grid;
mod handlers;
pub mod keyboard;
pub mod modes;
pub mod mouse;
pub mod screen;
pub mod scrollback;
pub mod style;

pub use block::{BlockTracker, CommandBlock};
pub use cell::{Cell, CellWidth, Row};
pub use grid::{Cursor, Grid, PrintOptions};
pub use keyboard::{KeyboardSetMode, KittyKeyboard};
pub use modes::Modes;
pub use mouse::{Mods, MouseButton, MouseEventKind, MouseTracking};
pub use screen::{ScreenKind, Screens};
pub use scrollback::Scrollback;
pub use style::{Color, Style, Underline};

use crate::parser::osc::{ClipboardData, percent_decode, semantic_option};
use crate::parser::{
    Action, ApcHandler, DcsHandler, Hyperlink, OscCommand, Parser, SemanticAction, SemanticPrompt,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerminalSize {
    pub rows: usize,
    pub cols: usize,
    pub width_px: usize,
    pub height_px: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TerminalEvent {
    Reply(Vec<u8>),
    Damage,
    Bell,
    Title(String),
    WorkingDirectory(String),
    Progress {
        state: i32,
        value: i32,
    },
    PointerShape(Option<String>),
    /// OSC 52 set: the program wants to set the clipboard. `data` is
    /// base64. The host decodes it and sets the clipboard.
    ClipboardSet {
        target: String,
        data: String,
    },
    /// OSC 52 query: the program asks for the clipboard. The host must
    /// get user consent before it replies (feature 13).
    ClipboardQuery {
        target: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub rows: Vec<Row>,
    pub cursor: Cursor,
    pub screen: ScreenKind,
    pub modes: Modes,
    pub scrollback_rows: usize,
}

#[derive(Clone, Debug)]
pub struct Terminal {
    screens: Screens,
    scrollback: Scrollback,
    modes: Modes,
    keyboard: KittyKeyboard,
    current_style: Style,
    parser: Parser,
    dcs: DcsHandler,
    apc: ApcHandler,
    blocks: BlockTracker,
    hyperlinks: Vec<String>,
    palette: [Color; 256],
    dynamic_colors: HashMap<u16, Color>,
    current_hyperlink: Option<u32>,
    dec_special_graphics: bool,
    size_px: (usize, usize),
}

impl Terminal {
    pub fn new(rows: usize, cols: usize, scrollback_limit: usize) -> Self {
        Self {
            screens: Screens::new(rows, cols),
            scrollback: Scrollback::new(scrollback_limit),
            modes: Modes::new(),
            keyboard: KittyKeyboard::default(),
            current_style: Style::default(),
            parser: Parser::new(),
            dcs: DcsHandler::default(),
            apc: ApcHandler::default(),
            blocks: BlockTracker::default(),
            hyperlinks: Vec::new(),
            palette: default_palette(),
            dynamic_colors: HashMap::new(),
            current_hyperlink: None,
            dec_special_graphics: false,
            size_px: (0, 0),
        }
    }

    pub fn size(&self) -> TerminalSize {
        let grid = self.screens.active();
        TerminalSize {
            rows: grid.rows(),
            cols: grid.cols(),
            width_px: self.size_px.0,
            height_px: self.size_px.1,
        }
    }

    pub fn resize(
        &mut self,
        rows: usize,
        cols: usize,
        width_px: usize,
        height_px: usize,
    ) -> Vec<TerminalEvent> {
        let (primary_overflow, _) = self.screens.resize(rows, cols);
        for row in primary_overflow {
            self.scrollback.push(row);
        }
        self.size_px = (width_px, height_px);
        self.modes.synchronized_output = false;
        if self.modes.in_band_resize {
            vec![TerminalEvent::Reply(
                format!("\x1b[48;{rows};{cols};{width_px};{height_px}t").into_bytes(),
            )]
        } else {
            Vec::new()
        }
    }

    pub fn screens(&self) -> &Screens {
        &self.screens
    }

    pub fn screens_mut(&mut self) -> &mut Screens {
        &mut self.screens
    }

    pub fn modes(&self) -> Modes {
        self.modes
    }

    pub fn modes_mut(&mut self) -> &mut Modes {
        &mut self.modes
    }

    pub fn keyboard(&self) -> &KittyKeyboard {
        &self.keyboard
    }

    pub fn keyboard_mut(&mut self) -> &mut KittyKeyboard {
        &mut self.keyboard
    }

    pub fn scrollback(&self) -> &Scrollback {
        &self.scrollback
    }

    pub fn scrollback_mut(&mut self) -> &mut Scrollback {
        &mut self.scrollback
    }

    pub fn current_style(&self) -> &Style {
        &self.current_style
    }

    pub fn current_style_mut(&mut self) -> &mut Style {
        &mut self.current_style
    }

    pub fn palette_color(&self, index: u8) -> Color {
        self.palette[index as usize]
    }

    pub fn set_palette_color(&mut self, index: u8, color: Color) {
        self.palette[index as usize] = color;
    }

    pub fn reset_palette_color(&mut self, index: u8) {
        self.palette[index as usize] = default_palette()[index as usize];
    }

    pub fn dynamic_color(&self, key: u16) -> Option<Color> {
        self.dynamic_colors.get(&key).copied()
    }

    pub fn set_dynamic_color(&mut self, key: u16, color: Color) {
        self.dynamic_colors.insert(key, color);
    }

    pub fn reset_dynamic_color(&mut self, key: u16) {
        self.dynamic_colors.remove(&key);
    }

    pub fn set_current_hyperlink(&mut self, link: Hyperlink) {
        self.current_hyperlink = link.uri.map(|uri| {
            if let Some(index) = self.hyperlinks.iter().position(|item| item == &uri) {
                index as u32
            } else {
                self.hyperlinks.push(uri);
                (self.hyperlinks.len() - 1) as u32
            }
        });
    }

    pub fn hyperlink(&self, id: u32) -> Option<&str> {
        self.hyperlinks.get(id as usize).map(String::as_str)
    }

    pub fn blocks(&self) -> &BlockTracker {
        &self.blocks
    }

    pub fn blocks_mut(&mut self) -> &mut BlockTracker {
        &mut self.blocks
    }

    /// Encodes one mouse event for the program. `col` and `row` are
    /// 1-based cell positions. Returns the bytes to write to the PTY,
    /// or `None` when the mode does not report this event.
    pub fn mouse_event(
        &self,
        kind: MouseEventKind,
        button: MouseButton,
        col: usize,
        row: usize,
        mods: Mods,
    ) -> Option<Vec<u8>> {
        mouse::encode(
            self.modes.mouse_tracking,
            self.modes.mouse_sgr,
            kind,
            button,
            col,
            row,
            mods,
        )
    }

    /// Builds the OSC 52 reply for a clipboard query. Call this only
    /// after the user gave consent (feature 13). `data` is the
    /// base64-encoded clipboard text.
    pub fn clipboard_reply(target: &str, data: &str) -> Vec<u8> {
        format!("\x1b]52;{target};{data}\x1b\\").into_bytes()
    }

    pub fn feed(&mut self, bytes: &[u8], time_ms: u64) -> Vec<TerminalEvent> {
        let actions = self.parser.feed(bytes);
        let mut events = Vec::new();
        let mut changed = false;
        for action in actions {
            changed |= self.handle_action(action, time_ms, &mut events);
        }
        if changed {
            events.push(TerminalEvent::Damage);
        }
        events
    }

    fn handle_action(
        &mut self,
        action: Action,
        time_ms: u64,
        events: &mut Vec<TerminalEvent>,
    ) -> bool {
        match action {
            Action::Print(character) => {
                self.print_char(character);
                true
            }
            Action::Execute(byte) => self.execute(byte, events),
            Action::Osc(command) => self.handle_osc(command, time_ms, events),
            Action::DcsHook(header) => {
                self.dcs.hook(&header);
                false
            }
            Action::DcsPut(byte) => {
                self.dcs.put(byte);
                false
            }
            Action::DcsUnhook => {
                if let Some(command) = self.dcs.unhook() {
                    return self.handle_dcs_command(command, events);
                }
                false
            }
            Action::ApcStart => {
                self.apc.start();
                false
            }
            Action::ApcPut(byte) => {
                self.apc.put(byte);
                false
            }
            Action::ApcEnd => {
                self.apc.end();
                false
            }
            Action::Csi(csi) => self.handle_csi(csi, events),
            Action::Esc(esc) => self.handle_esc(esc),
        }
    }

    fn execute(&mut self, byte: u8, events: &mut Vec<TerminalEvent>) -> bool {
        match byte {
            b'\r' => self.screens.active_mut().carriage_return(),
            b'\n' | 0x0B | 0x0C => self.line_feed(),
            0x08 => self.screens.active_mut().move_left(1),
            b'\t' => self.screens.active_mut().tab(),
            0x0E => self.set_shift_charset(true),
            0x0F => self.set_shift_charset(false),
            0x07 => events.push(TerminalEvent::Bell),
            _ => return false,
        }
        true
    }

    fn handle_osc(
        &mut self,
        command: OscCommand,
        time_ms: u64,
        events: &mut Vec<TerminalEvent>,
    ) -> bool {
        match command {
            OscCommand::ChangeTitle(title) => {
                events.push(TerminalEvent::Title(title));
                true
            }
            OscCommand::WorkingDirectory(path) => {
                events.push(TerminalEvent::WorkingDirectory(path));
                true
            }
            OscCommand::Hyperlink(link) => {
                self.set_current_hyperlink(link);
                true
            }
            OscCommand::Progress { state, value } => {
                events.push(TerminalEvent::Progress { state, value });
                true
            }
            OscCommand::PointerShape(shape) => {
                events.push(TerminalEvent::PointerShape(shape));
                true
            }
            OscCommand::Clipboard { target, data } => {
                match data {
                    ClipboardData::Set(value) => {
                        events.push(TerminalEvent::ClipboardSet {
                            target,
                            data: value,
                        });
                    }
                    ClipboardData::Query => {
                        events.push(TerminalEvent::ClipboardQuery { target });
                    }
                }
                false
            }
            OscCommand::SemanticPrompt(prompt) => {
                self.handle_semantic_prompt(&prompt, time_ms);
                true
            }
            OscCommand::Color { number, payload } => {
                self.handle_color_osc(number, &payload, events)
            }
            OscCommand::KittyColor(payload) => self.handle_kitty_color(&payload, events),
            OscCommand::Unknown { .. } => false,
        }
    }

    fn handle_semantic_prompt(&mut self, prompt: &SemanticPrompt, time_ms: u64) {
        if self.screens.active_kind() != ScreenKind::Primary {
            return;
        }
        let row = self.screens.active().cursor().row;
        match prompt.action {
            SemanticAction::PromptStart => {
                let id = self.blocks.prompt_start(row);
                self.screens.active_mut().set_block_id(Some(id));
            }
            SemanticAction::InputStart => {
                self.blocks.input_start(row);
                let id = self.blocks.open_id();
                self.screens.active_mut().set_block_id(id);
            }
            SemanticAction::OutputStart => {
                let command = semantic_option(&prompt.options, "cmdline")
                    .and_then(percent_decode)
                    .or_else(|| {
                        semantic_option(&prompt.options, "cmdline_url").and_then(percent_decode)
                    })
                    .unwrap_or_else(|| self.row_text(row).trim_end().to_string());
                self.blocks.output_start(row, time_ms, command);
                let id = self.blocks.open_id();
                self.screens.active_mut().set_block_id(id);
            }
            SemanticAction::CommandEnd => {
                let id = self.blocks.open_id();
                self.screens.active_mut().set_block_id(id);
                let status = prompt
                    .options
                    .split(';')
                    .next()
                    .and_then(|value| value.parse::<i32>().ok());
                self.blocks.command_end(time_ms, status);
            }
            _ => {}
        }
    }

    pub fn print_char(&mut self, character: char) {
        let character = if self.dec_special_graphics {
            dec_special_character(character)
        } else {
            character
        };
        let is_primary = self.screens.active_kind() == ScreenKind::Primary;
        let style = self.current_style.clone();
        let hyperlink = self.current_hyperlink;
        let insert = self.modes.insert;
        let wraparound = self.modes.wraparound;
        let options = PrintOptions {
            style: &style,
            hyperlink,
            block_id: self.blocks.open_id(),
            insert,
            wraparound,
        };
        if is_primary {
            self.screens
                .active_mut()
                .put_char(character, options, Some(&mut self.scrollback));
        } else {
            self.screens.active_mut().put_char(character, options, None);
        }
    }

    pub fn line_feed(&mut self) {
        if self.screens.active_kind() == ScreenKind::Primary {
            self.screens
                .active_mut()
                .line_feed(Some(&mut self.scrollback));
        } else {
            self.screens.active_mut().line_feed(None);
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let rows = self
            .screens
            .active()
            .cells()
            .iter()
            .enumerate()
            .filter(|(index, row)| {
                let Some(id) = row.block_id else {
                    return true;
                };
                self.blocks
                    .get(id)
                    .is_none_or(|block| !block.collapsed || *index == block.command_row)
            })
            .map(|(_, row)| row.clone())
            .collect();
        Snapshot {
            rows,
            cursor: self.screens.active().cursor(),
            screen: self.screens.active_kind(),
            modes: self.modes,
            scrollback_rows: self.scrollback.len(),
        }
    }

    pub fn row_text(&self, row: usize) -> String {
        self.screens
            .active()
            .row(row)
            .map_or_else(String::new, Row::text)
    }
}

fn default_palette() -> [Color; 256] {
    let mut palette = [Color::Default; 256];
    const BASE: [(u8, u8, u8); 16] = [
        (0, 0, 0),
        (205, 0, 0),
        (0, 205, 0),
        (205, 205, 0),
        (0, 0, 238),
        (205, 0, 205),
        (0, 205, 205),
        (229, 229, 229),
        (127, 127, 127),
        (255, 0, 0),
        (0, 255, 0),
        (255, 255, 0),
        (92, 92, 255),
        (255, 0, 255),
        (0, 255, 255),
        (255, 255, 255),
    ];
    for (index, (red, green, blue)) in BASE.into_iter().enumerate() {
        palette[index] = Color::Rgb(red, green, blue);
    }
    let levels = [0, 95, 135, 175, 215, 255];
    for (value, color) in palette[16..=231].iter_mut().enumerate() {
        let red = levels[value / 36];
        let green = levels[(value / 6) % 6];
        let blue = levels[value % 6];
        *color = Color::Rgb(red, green, blue);
    }
    for (index, color) in palette[232..=255].iter_mut().enumerate() {
        let level = 8 + index as u8 * 10;
        *color = Color::Rgb(level, level, level);
    }
    palette
}

fn dec_special_character(character: char) -> char {
    match character {
        '`' => '◆',
        'a' => '▒',
        'b' => '\t',
        'c' => '\x0c',
        'd' => '\r',
        'e' => '\n',
        'f' => '°',
        'g' => '±',
        'h' => '␤',
        'i' => '\x0b',
        'j' => '┘',
        'k' => '┐',
        'l' => '┌',
        'm' => '└',
        'n' => '┼',
        'o' => '⎺',
        'p' => '⎻',
        'q' => '─',
        'r' => '⎼',
        's' => '⎽',
        't' => '├',
        'u' => '┤',
        'v' => '┴',
        'w' => '┬',
        'x' => '│',
        'y' => '≤',
        'z' => '≥',
        '{' => 'π',
        '|' => '≠',
        '}' => '£',
        '~' => '·',
        _ => character,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_screens_independent() {
        let mut terminal = Terminal::new(2, 4, 10);
        terminal.print_char('p');
        terminal.screens_mut().enter_alternate(true);
        terminal.print_char('a');
        assert_eq!(terminal.row_text(0), "a   ");
        terminal.screens_mut().leave_alternate();
        assert_eq!(terminal.row_text(0), "p   ");
    }

    #[test]
    fn resize_clears_synchronized_output() {
        let mut terminal = Terminal::new(2, 4, 10);
        terminal.modes_mut().synchronized_output = true;
        terminal.resize(2, 8, 640, 320);
        assert!(!terminal.modes().synchronized_output);
        assert_eq!(terminal.size().cols, 8);
        assert_eq!(terminal.size().width_px, 640);
    }

    #[test]
    fn stores_hyperlinks_once() {
        let mut terminal = Terminal::new(2, 4, 10);
        let link = Hyperlink {
            id: None,
            uri: Some("https://example.com".into()),
        };
        terminal.set_current_hyperlink(link.clone());
        terminal.set_current_hyperlink(link);
        assert_eq!(terminal.hyperlink(0), Some("https://example.com"));
    }
}
