use super::mouse::MouseTracking;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Modes {
    pub application_cursor: bool,
    pub application_keypad: bool,
    pub bracketed_paste: bool,
    pub focus_events: bool,
    pub in_band_resize: bool,
    pub insert: bool,
    pub mouse_tracking: MouseTracking,
    pub mouse_sgr: bool,
    pub origin: bool,
    pub synchronized_output: bool,
    pub visibility_reports: bool,
    pub wraparound: bool,
}

impl Modes {
    pub fn new() -> Self {
        Self {
            wraparound: true,
            ..Self::default()
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }
}
