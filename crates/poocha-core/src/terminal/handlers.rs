use crate::parser::{Csi, DcsCommand, Esc};

use super::keyboard::KeyboardSetMode;
use super::screen::ScreenKind;
use super::style::{Color, Underline};
use super::{MouseTracking, Style, Terminal, TerminalEvent};

impl Terminal {
    pub(crate) fn handle_csi(&mut self, csi: Csi, events: &mut Vec<TerminalEvent>) -> bool {
        let params = csi.params();
        match (csi.intermediates(), csi.final_byte) {
            (b"?", b'u') => {
                events.push(reply(format!("\x1b[?{}u", self.keyboard.flags())));
                true
            }
            (b">", b'u') => {
                self.keyboard.push(param(params, 0, 1) as u8);
                true
            }
            (b"=", b'u') => {
                let mode = match param(params, 1, 1) {
                    2 => KeyboardSetMode::Or,
                    3 => KeyboardSetMode::Clear,
                    _ => KeyboardSetMode::Set,
                };
                self.keyboard.set(mode, param(params, 0, 0) as u8);
                true
            }
            (b"<", b'u') => {
                self.keyboard.pop(param(params, 0, 1) as usize);
                true
            }
            (b">", b'q') if params.first() == Some(&0) => {
                events.push(reply(format!("\x1bP>|poocha {}\x1b\\", crate::version())));
                true
            }
            (b"", b'A') => {
                self.screens
                    .active_mut()
                    .move_up(param(params, 0, 1) as usize);
                true
            }
            (b"", b'B') => {
                self.screens
                    .active_mut()
                    .move_down(param(params, 0, 1) as usize);
                true
            }
            (b"", b'C') => {
                self.screens
                    .active_mut()
                    .move_right(param(params, 0, 1) as usize);
                true
            }
            (b"", b'D') => {
                self.screens
                    .active_mut()
                    .move_left(param(params, 0, 1) as usize);
                true
            }
            (b"", b'E') => {
                let grid = self.screens.active_mut();
                grid.move_down(param(params, 0, 1) as usize);
                grid.carriage_return();
                true
            }
            (b"", b'F') => {
                let grid = self.screens.active_mut();
                grid.move_up(param(params, 0, 1) as usize);
                grid.carriage_return();
                true
            }
            (b"", b'G') | (b"", b'`') => {
                let row = self.screens.active().cursor().row;
                self.screens
                    .active_mut()
                    .set_cursor(row, one_based(params, 0, 1) - 1);
                true
            }
            (b"", b'H') | (b"", b'f') => {
                let mut row = one_based(params, 0, 1) - 1;
                if self.modes.origin {
                    row += self.screens.active().scroll_top();
                }
                let col = one_based(params, 1, 1) - 1;
                self.screens.active_mut().set_cursor(row, col);
                true
            }
            (b"", b'd') => {
                let mut row = one_based(params, 0, 1) - 1;
                if self.modes.origin {
                    row += self.screens.active().scroll_top();
                }
                let col = self.screens.active().cursor().col;
                self.screens.active_mut().set_cursor(row, col);
                true
            }
            (b"", b'J') => {
                let mode = param(params, 0, 0);
                if mode == 22 {
                    self.scrollback.clear();
                } else {
                    self.screens.active_mut().erase_display(mode, false);
                    if mode == 3 {
                        self.scrollback.clear();
                    }
                }
                true
            }
            (b"", b'K') => {
                self.screens
                    .active_mut()
                    .erase_line(param(params, 0, 0), false);
                true
            }
            (b"", b'X') => {
                self.screens
                    .active_mut()
                    .erase_chars(param(params, 0, 1) as usize, false);
                true
            }
            (b"", b'@') => {
                self.screens
                    .active_mut()
                    .insert_chars(param(params, 0, 1) as usize);
                true
            }
            (b"", b'P') => {
                self.screens
                    .active_mut()
                    .delete_chars(param(params, 0, 1) as usize);
                true
            }
            (b"", b'L') => {
                self.screens
                    .active_mut()
                    .insert_lines(param(params, 0, 1) as usize);
                true
            }
            (b"", b'M') => {
                let count = param(params, 0, 1) as usize;
                if self.screens.active_kind() == ScreenKind::Primary {
                    self.screens
                        .active_mut()
                        .delete_lines(count, Some(&mut self.scrollback));
                } else {
                    self.screens.active_mut().delete_lines(count, None);
                }
                true
            }
            (b"", b'S') => {
                let count = param(params, 0, 1) as usize;
                if self.screens.active_kind() == ScreenKind::Primary {
                    self.screens
                        .active_mut()
                        .scroll_up(count, Some(&mut self.scrollback));
                } else {
                    self.screens.active_mut().scroll_up(count, None);
                }
                true
            }
            (b"", b'T') => {
                if params.len() <= 1 {
                    self.screens
                        .active_mut()
                        .scroll_down(param(params, 0, 1) as usize);
                }
                true
            }
            (b"", b'r') => {
                let rows = self.screens.active().rows() as u16;
                self.screens
                    .active_mut()
                    .set_scroll_region(one_based(params, 0, 1) - 1, one_based(params, 1, rows) - 1);
                true
            }
            (b"", b's') => {
                self.screens.active_mut().save_cursor();
                true
            }
            (b"", b'u') => {
                self.screens.active_mut().restore_cursor();
                true
            }
            (b"", b'm') => {
                self.apply_sgr(&csi);
                true
            }
            (b"", b'g') => {
                self.screens
                    .active_mut()
                    .clear_tab_stop(param(params, 0, 0) == 3);
                true
            }
            (b"", b'h') => {
                self.set_mode(param(params, 0, 0), true);
                true
            }
            (b"", b'l') => {
                self.set_mode(param(params, 0, 0), false);
                true
            }
            (b"?", b'h') => {
                self.set_private_mode(param(params, 0, 0), true);
                true
            }
            (b"?", b'l') => {
                self.set_private_mode(param(params, 0, 0), false);
                true
            }
            (b"", b't') => self.size_report(param(params, 0, 0), events),
            (b"", b'n') if param(params, 0, 0) == 6 => {
                let cursor = self.screens.active().cursor();
                events.push(reply(format!(
                    "\x1b[{};{}R",
                    cursor.row + 1,
                    cursor.col + 1
                )));
                true
            }
            (b"", b'c') => {
                events.push(reply("\x1b[?62;1;2;6;8;9;15;22c"));
                true
            }
            (b">", b'c') => {
                // Secondary device attributes. Vim waits for this reply
                // before it draws the first screen.
                events.push(reply("\x1b[>1;0;0c"));
                true
            }
            _ => false,
        }
    }

    pub(crate) fn handle_esc(&mut self, esc: Esc) -> bool {
        match (esc.intermediates(), esc.final_byte) {
            (b"", b'7') => {
                self.screens.active_mut().save_cursor();
                true
            }
            (b"", b'8') => {
                self.screens.active_mut().restore_cursor();
                true
            }
            (b"", b'c') => {
                self.reset();
                true
            }
            (b"", b'D') => {
                self.line_feed();
                true
            }
            (b"", b'E') => {
                self.line_feed();
                self.screens.active_mut().carriage_return();
                true
            }
            (b"", b'M') => {
                self.screens.active_mut().reverse_index();
                true
            }
            (b"", b'H') => {
                self.screens.active_mut().set_tab_stop();
                true
            }
            (b"(", b'0') | (b")", b'0') => {
                self.dec_special_graphics = true;
                true
            }
            (b"(", b'B') | (b")", b'B') => {
                self.dec_special_graphics = false;
                true
            }
            _ => false,
        }
    }

    pub(crate) fn set_shift_charset(&mut self, dec_special: bool) {
        self.dec_special_graphics = dec_special;
    }

    pub(crate) fn reset(&mut self) {
        let size = self.size();
        let limit = self.scrollback.limit();
        *self = Self::new(size.rows, size.cols, limit);
    }

    pub(crate) fn handle_color_osc(
        &mut self,
        number: u16,
        payload: &str,
        events: &mut Vec<TerminalEvent>,
    ) -> bool {
        match number {
            104 => {
                if payload.is_empty() {
                    for index in 0..=255 {
                        self.reset_palette_color(index);
                    }
                } else {
                    for item in payload
                        .split(';')
                        .filter_map(|item| item.parse::<u8>().ok())
                    {
                        self.reset_palette_color(item);
                    }
                }
                true
            }
            105 | 110..=119 => {
                let key = if number == 105 { 5 } else { number - 100 };
                self.reset_dynamic_color(key);
                true
            }
            4 => {
                let mut changed = false;
                let parts: Vec<&str> = payload.split(';').collect();
                let (pairs, _) = parts.as_chunks::<2>();
                for [index_text, color_text] in pairs {
                    let Ok(index) = index_text.parse::<u8>() else {
                        continue;
                    };
                    if *color_text == "?" {
                        events.push(color_reply(4, Some(index), self.palette_color(index)));
                    } else if let Some(color) = parse_color(color_text) {
                        self.set_palette_color(index, color);
                        changed = true;
                    }
                }
                changed || parts.contains(&"?")
            }
            5 | 10..=19 => {
                if payload == "?" {
                    events.push(color_reply(
                        number,
                        None,
                        self.dynamic_color(number).unwrap_or_default(),
                    ));
                } else if let Some(color) = parse_color(payload) {
                    self.set_dynamic_color(number, color);
                }
                true
            }
            _ => false,
        }
    }

    pub(crate) fn handle_kitty_color(
        &mut self,
        payload: &str,
        events: &mut Vec<TerminalEvent>,
    ) -> bool {
        let mut handled = false;
        for part in payload.split(';') {
            let Some((key, value)) = part.split_once('=') else {
                continue;
            };
            let Some(target) = kitty_color_target(key) else {
                continue;
            };
            match target {
                ColorTarget::Palette(index) => {
                    if value == "?" {
                        events.push(color_reply(4, Some(index), self.palette_color(index)));
                    } else if let Some(color) = parse_color(value) {
                        self.set_palette_color(index, color);
                    }
                }
                ColorTarget::Dynamic(number) => {
                    if value == "?" {
                        events.push(color_reply(
                            number,
                            None,
                            self.dynamic_color(number).unwrap_or_default(),
                        ));
                    } else if let Some(color) = parse_color(value) {
                        self.set_dynamic_color(number, color);
                    }
                }
            }
            handled = true;
        }
        handled
    }

    pub(crate) fn handle_dcs_command(
        &mut self,
        command: DcsCommand,
        events: &mut Vec<TerminalEvent>,
    ) -> bool {
        match command {
            DcsCommand::XtGetTcap(data) => {
                let name = hex_decode(&data).unwrap_or_default();
                let value = match name.as_slice() {
                    b"TN" => Some(b"poocha".as_slice()),
                    b"RGB" | b"Tc" => Some(b"".as_slice()),
                    _ => None,
                };
                if let Some(value) = value {
                    let mut response = b"\x1bP1+r".to_vec();
                    response.extend(data);
                    response.push(b'=');
                    response.extend(hex_encode(value));
                    response.extend(b"\x1b\\");
                    events.push(TerminalEvent::Reply(response));
                }
                true
            }
            DcsCommand::DecRqss(data) => {
                let body = match data.as_slice() {
                    b"m" => Some(b"0m".as_slice()),
                    b"r" => Some(b"1;1r".as_slice()),
                    b" q" => Some(b"1 q".as_slice()),
                    _ => None,
                };
                if let Some(body) = body {
                    let mut response = b"\x1bP1$r".to_vec();
                    response.extend(body);
                    response.extend(b"\x1b\\");
                    events.push(TerminalEvent::Reply(response));
                }
                true
            }
        }
    }

    fn set_mode(&mut self, mode: u16, value: bool) {
        if mode == 4 {
            self.modes.insert = value;
        }
    }

    fn set_private_mode(&mut self, mode: u16, value: bool) {
        match mode {
            1 => self.modes.application_cursor = value,
            47 | 1047 => {
                if value {
                    self.screens.enter_alternate(false);
                } else {
                    self.screens.leave_alternate();
                }
            }
            1000..=1003 => {
                self.modes.mouse_tracking = if !value {
                    MouseTracking::Off
                } else {
                    match mode {
                        1000 => MouseTracking::Normal,
                        1002 => MouseTracking::ButtonEvent,
                        _ => MouseTracking::AnyEvent,
                    }
                };
            }
            1004 => self.modes.focus_events = value,
            1006 => self.modes.mouse_sgr = value,
            1048 => {
                if value {
                    self.screens.active_mut().save_cursor();
                } else {
                    self.screens.active_mut().restore_cursor();
                }
            }
            1049 => {
                if value {
                    self.screens.active_mut().save_cursor();
                    self.screens.enter_alternate(true);
                } else {
                    self.screens.leave_alternate();
                    self.screens.active_mut().restore_cursor();
                }
            }
            2004 => self.modes.bracketed_paste = value,
            2026 => self.modes.synchronized_output = value,
            2033 => self.modes.visibility_reports = value,
            2048 => self.modes.in_band_resize = value,
            _ => {}
        }
    }

    fn size_report(&self, mode: u16, events: &mut Vec<TerminalEvent>) -> bool {
        let size = self.size();
        let text = match mode {
            14 => format!("\x1b[4;{};{}t", size.height_px, size.width_px),
            16 => {
                let cell_height = size.height_px.checked_div(size.rows).unwrap_or_default();
                let cell_width = size.width_px.checked_div(size.cols).unwrap_or_default();
                format!("\x1b[6;{cell_height};{cell_width}t")
            }
            18 => format!("\x1b[8;{};{}t", size.rows, size.cols),
            _ => return false,
        };
        events.push(reply(text));
        true
    }

    fn apply_sgr(&mut self, csi: &Csi) {
        let params = csi.params();
        if params.is_empty() {
            self.current_style = Style::default();
            return;
        }
        let mut index = 0;
        while index < params.len() {
            match params[index] {
                0 => self.current_style = Style::default(),
                1 => self.current_style.bold = true,
                2 => self.current_style.faint = true,
                3 => self.current_style.italic = true,
                4 => {
                    if csi.has_colon_after(index) {
                        self.current_style.underline =
                            match params.get(index + 1).copied().unwrap_or(1) {
                                0 => Underline::None,
                                2 => Underline::Double,
                                3 => Underline::Curly,
                                4 => Underline::Dotted,
                                5 => Underline::Dashed,
                                _ => Underline::Single,
                            };
                        index += 1;
                    } else {
                        self.current_style.underline = Underline::Single;
                    }
                }
                5 | 6 => self.current_style.blink = true,
                7 => self.current_style.inverse = true,
                8 => self.current_style.hidden = true,
                9 => self.current_style.strikeout = true,
                22 => {
                    self.current_style.bold = false;
                    self.current_style.faint = false;
                }
                23 => self.current_style.italic = false,
                24 => self.current_style.underline = Underline::None,
                25 => self.current_style.blink = false,
                27 => self.current_style.inverse = false,
                28 => self.current_style.hidden = false,
                29 => self.current_style.strikeout = false,
                30..=37 => {
                    self.current_style.foreground = Color::Indexed((params[index] - 30) as u8)
                }
                38 => {
                    if let Some((color, used)) = extended_color(csi, index) {
                        self.current_style.foreground = color;
                        index += used;
                    }
                }
                39 => self.current_style.foreground = Color::Default,
                40..=47 => {
                    self.current_style.background = Color::Indexed((params[index] - 40) as u8)
                }
                48 => {
                    if let Some((color, used)) = extended_color(csi, index) {
                        self.current_style.background = color;
                        index += used;
                    }
                }
                49 => self.current_style.background = Color::Default,
                58 => {
                    if let Some((color, used)) = extended_color(csi, index) {
                        self.current_style.underline_color = color;
                        index += used;
                    }
                }
                59 => self.current_style.underline_color = Color::Default,
                90..=97 => {
                    self.current_style.foreground = Color::Indexed((params[index] - 90 + 8) as u8)
                }
                100..=107 => {
                    self.current_style.background = Color::Indexed((params[index] - 100 + 8) as u8)
                }
                _ => {}
            }
            index += 1;
        }
    }
}

#[derive(Clone, Copy)]
enum ColorTarget {
    Palette(u8),
    Dynamic(u16),
}

fn kitty_color_target(key: &str) -> Option<ColorTarget> {
    match key {
        "foreground" => Some(ColorTarget::Dynamic(10)),
        "background" => Some(ColorTarget::Dynamic(11)),
        "cursor" => Some(ColorTarget::Dynamic(12)),
        "selection_foreground" => Some(ColorTarget::Dynamic(17)),
        "selection_background" => Some(ColorTarget::Dynamic(19)),
        _ => key
            .strip_prefix("color")
            .and_then(|value| value.parse::<u8>().ok())
            .map(ColorTarget::Palette),
    }
}

fn parse_color(value: &str) -> Option<Color> {
    if let Some(hex) = value.strip_prefix('#') {
        return match hex.len() {
            3 => Some(Color::Rgb(
                hex_byte(&hex[0..1])? * 17,
                hex_byte(&hex[1..2])? * 17,
                hex_byte(&hex[2..3])? * 17,
            )),
            6 => Some(Color::Rgb(
                hex_byte(&hex[0..2])?,
                hex_byte(&hex[2..4])?,
                hex_byte(&hex[4..6])?,
            )),
            12 => Some(Color::Rgb(
                hex_byte(&hex[0..2])?,
                hex_byte(&hex[4..6])?,
                hex_byte(&hex[8..10])?,
            )),
            _ => None,
        };
    }
    if let Some(parts) = value.strip_prefix("rgb:") {
        let channels: Vec<&str> = parts.split('/').collect();
        if channels.len() == 3 {
            let mut rgb = [0; 3];
            for (index, channel) in channels.into_iter().enumerate() {
                let value = hex_value(channel)?;
                rgb[index] = (value >> (channel.len().saturating_sub(2) * 4)) as u8;
            }
            return Some(Color::Rgb(rgb[0], rgb[1], rgb[2]));
        }
    }
    None
}

fn hex_value(value: &str) -> Option<u32> {
    u32::from_str_radix(value, 16).ok()
}

fn hex_byte(value: &str) -> Option<u8> {
    u8::from_str_radix(value, 16).ok()
}

fn color_reply(number: u16, index: Option<u8>, color: Color) -> TerminalEvent {
    let index_text = index.map_or_else(String::new, |value| value.to_string());
    let color_text = match color {
        Color::Rgb(red, green, blue) => {
            format!("rgb:{red:02x}{red:02x}/{green:02x}{green:02x}/{blue:02x}{blue:02x}")
        }
        Color::Indexed(index) => {
            format!("rgb:{index:02x}{index:02x}/{index:02x}{index:02x}/{index:02x}{index:02x}")
        }
        Color::Default => "rgb:0000/0000/0000".into(),
    };
    let payload = if index.is_some() {
        format!("{index_text};{color_text}")
    } else {
        color_text
    };
    reply(format!("\x1b]{number};{payload}\x1b\\"))
}

fn hex_decode(data: &[u8]) -> Option<Vec<u8>> {
    if !data.len().is_multiple_of(2) {
        return None;
    }
    let mut result = Vec::with_capacity(data.len() / 2);
    let (pairs, _) = data.as_chunks::<2>();
    for pair in pairs {
        let value = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
        result.push(value);
    }
    Some(result)
}

fn hex_encode(data: &[u8]) -> Vec<u8> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut result = Vec::with_capacity(data.len() * 2);
    for &byte in data {
        result.push(HEX[(byte >> 4) as usize]);
        result.push(HEX[(byte & 0x0F) as usize]);
    }
    result
}

fn param(params: &[u16], index: usize, default: u16) -> u16 {
    params.get(index).copied().unwrap_or(default)
}

fn one_based(params: &[u16], index: usize, default: u16) -> usize {
    param(params, index, default).max(1) as usize
}

fn extended_color(csi: &Csi, index: usize) -> Option<(Color, usize)> {
    let params = csi.params();
    let mode = params.get(index + 1).copied()?;
    if mode == 5 {
        return params
            .get(index + 2)
            .map(|value| (Color::Indexed(*value as u8), 2));
    }
    if mode != 2 {
        return None;
    }
    let red = params.get(index + 2).copied()?;
    let green = params.get(index + 3).copied()?;
    let blue = params.get(index + 4).copied()?;
    Some((Color::Rgb(red as u8, green as u8, blue as u8), 4))
}

fn reply(text: impl Into<String>) -> TerminalEvent {
    TerminalEvent::Reply(text.into().into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kitty_set_or_updates_flags() {
        let mut terminal = Terminal::new(2, 10, 10);
        terminal.feed(b"\x1b[>5u", 0);
        terminal.feed(b"\x1b[=2;2u", 0);
        assert_eq!(terminal.keyboard().flags(), 7);
    }
}
