use std::time::{Instant, Duration};
use cichlid::HSV;
use cichlid::prelude::*;
use embedded_graphics::prelude::*;
use smart_leds::RGB8;
use visor_common::AuraColor;
use crate::colors::{hsv_interpolate, hsv_to_rgb, shift_color};
use crate::hsv_colors::{*};

enum AuraState {
    Static(HSV),
    Rotating(Vec<HSV>, usize),
    None,
}

impl AuraState {
    pub fn new(color: AuraColor) -> Self {
        match color {
            AuraColor::Pride => AuraState::Rotating(vec![TRANS_BLUE, TRANS_PINK, TRANS_WHITE, NB_YELLOW, NB_WHITE, NB_PURPLE, NB_BLACK], 0),

            AuraColor::White => AuraState::Static(WHITE),
            AuraColor::Pink => AuraState::Static(PINK),
            AuraColor::Red => AuraState::Static(RED),
            AuraColor::Orange => AuraState::Static(ORANGE),
            AuraColor::Yellow => AuraState::Static(YELLOW),
            AuraColor::Green => AuraState::Static(GREEN),
            AuraColor::Cyan => AuraState::Static(CYAN),
            AuraColor::Blue => AuraState::Static(BLUE),
            AuraColor::Purple => AuraState::Static(PURPLE),
            AuraColor::Brown => AuraState::Static(BROWN),
            AuraColor::Black => AuraState::None,

            AuraColor::Rainbow => {
                let mut colors = vec![RED; 16];
                colors.rainbow_fill_single_cycle(0);
                AuraState::Rotating(colors, 0)
            },

            AuraColor::TransBlue => AuraState::Static(TRANS_BLUE),
            AuraColor::TransPink => AuraState::Static(TRANS_PINK),
        }
    }

    pub fn next(&mut self) -> HSV {
        match self {
            AuraState::Static(base) => shift_color(*base),
            AuraState::Rotating(values, offset) => {
                let result = values[*offset];
                *offset = (*offset + 1) % values.len();
                result
            },
            AuraState::None => BLACK,
        }
    }
}

pub struct AuraField {
    base: AuraState,
    start: HSV, target: HSV,
    start_time: Instant, target_time: Instant,
}

const DURATION_MS: u64 = 3_000;

impl AuraField {
    pub fn new(base: AuraColor) -> Self {
        let mut base = AuraState::new(base);
        let value = base.next();
        let mut result = AuraField {
            base: base,
            start: value,
            target: value,
            start_time: Instant::now(),
            target_time: Instant::now(),
        };
        result.update_target();
        result
    }

    pub fn set_base(&mut self, base: AuraColor) {
        // No need to update target: that will be handled by the next `update_target` call.
        self.base = AuraState::new(base);
    }

    fn update_target(&mut self) {
        self.target_time = self.start_time + Duration::from_millis(DURATION_MS);
        self.target = self.base.next();
    }

    pub fn render(&mut self, now: Instant) -> RGB8 {
        if now > self.target_time {
            self.start_time = self.target_time;
            self.start = self.target;
            self.update_target();
        }

        let color_hsv = hsv_interpolate(self.start, self.target, (((now - self.start_time).as_millis() * 256) as u64 / DURATION_MS) as u8);
        let color_rgb = hsv_to_rgb(color_hsv);
        RGB8::new(color_rgb.r(), color_rgb.g(), color_rgb.b())
    }
}
