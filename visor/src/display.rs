use embedded_graphics::{
    image::Image,
    mono_font::MonoTextStyle,
    pixelcolor::Rgb888,
    prelude::*,
    primitives::{Line, PrimitiveStyle},
    text::{renderer::TextRenderer, Text},
};
use esp_idf_hal::{gpio::OutputPin, peripheral::Peripheral, rmt::RmtChannel};
use visor_common::{Animation, Expression};
use ws2812_esp32_rmt_driver::Ws2812Esp32RmtDriverError;

mod sort;

type LedMatrix<'d> =
    ws2812_esp32_rmt_driver::lib_embedded_graphics::Ws2812DrawTarget<'d, ThatFuckingDisplayShape>;
struct ThatFuckingDisplayShape;
impl ws2812_esp32_rmt_driver::lib_embedded_graphics::LedPixelShape for ThatFuckingDisplayShape {
    fn size() -> Size {
        Size::new(32, 16)
    }

    fn pixel_index(point: Point) -> Option<usize> {
        // leds are apparently snaking along the display
        // pixels first increase along the first column downwards, then along the second column upwards etc.
        if point.x < 0 || point.x >= 32 || point.y < 0 || point.y >= 16 {
            None
        } else {
            let prev = point.x * 16;
            if point.x % 2 == 0 {
                Some((prev + point.y) as usize)
            } else {
                Some((prev + 15 - point.y) as usize)
            }
        }
    }
}

pub const GREEN: Rgb888 = Rgb888::new(0x04, 0x42, 0x03);
pub const PURPLE: Rgb888 = Rgb888::new(0x44, 0x07, 0x29);
pub const RED: Rgb888 = Rgb888::RED;

pub const SMALL_TEXT: MonoTextStyle<Rgb888> =
    MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_5X7, GREEN);
pub const BIG_TEXT: MonoTextStyle<Rgb888> =
    MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_6X13, RED);

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum InternalAnimation {
    Wink,
    ScrollText {
        line1: String,
        line2: String,
        width: u8,
        speed: u8,
    },
    Sort(self::sort::Sort),
}

#[derive(Clone, PartialEq, Eq)]
enum CurrentDisplay {
    Expression(Expression),
    Animation(InternalAnimation, u8),
    Text(String),
}

pub struct Display<'d> {
    ws2812_driver: LedMatrix<'d>,
    current_display: CurrentDisplay,
}

impl<'d> Display<'d> {
    pub fn new<C: Peripheral<P = impl RmtChannel> + 'd, P: Peripheral<P = impl OutputPin> + 'd>(
        channel: C,
        pin: P,
    ) -> Result<Self, Ws2812Esp32RmtDriverError> {
        let ws2812 = LedMatrix::new(channel, pin)?;

        Ok(Self {
            ws2812_driver: ws2812,
            current_display: CurrentDisplay::Expression(Expression::EyesOpen),
        })
    }

    pub fn set_brightness(&mut self, brightness: u8) {
        self.ws2812_driver.set_brightness(brightness);
    }

    pub fn expression(&mut self, expression: Expression) {
        self.current_display = CurrentDisplay::Expression(expression);
    }

    pub fn animation(&mut self, animation: Animation) {
        let anim = match animation {
            Animation::Awawawa => InternalAnimation::ScrollText {
                line1: "awawawaw".into(),
                line2: "wawawawa".into(),
                width: 40,
                speed: 40,
            },
            Animation::Wink => InternalAnimation::Wink,
            Animation::Bubblesort => InternalAnimation::Sort(self::sort::Sort::new_bubble()),
            Animation::Quicksort => InternalAnimation::Sort(self::sort::Sort::new_quick()),
        };
        self.current_display = CurrentDisplay::Animation(anim, 0);
    }

    pub fn text(&mut self, text: String) {
        self.current_display = CurrentDisplay::Text(text);
    }

    #[allow(dead_code)]
    pub fn scroll_text<S: Into<String>>(&mut self, line1: S, line2: S) {
        let line1 = line1.into();
        let line2 = line2.into();
        let width = measure_text_width(&SMALL_TEXT, &line1)
            .max(measure_text_width(&SMALL_TEXT, &line2))
            + SMALL_TEXT.font.character_size.width * 3;
        self.current_display = CurrentDisplay::Animation(
            InternalAnimation::ScrollText {
                line1,
                line2,
                width: width as _,
                speed: 100,
            },
            0,
        );
    }

    pub fn render(&mut self) -> Result<Option<u64>, Ws2812Esp32RmtDriverError> {
        self.ws2812_driver.clear_with_black()?;
        let sleep = match &mut self.current_display {
            CurrentDisplay::Expression(expr) => {
                display_expr(&mut self.ws2812_driver, *expr)?;
                None
            }
            CurrentDisplay::Animation(anim, state) => {
                let (next_state, sleep) = display_anim(&mut self.ws2812_driver, anim, state)?;
                if let Some(next_state) = next_state {
                    self.current_display = next_state;
                }
                sleep
            }
            CurrentDisplay::Text(text) => {
                display_text(&mut self.ws2812_driver, text)?;
                None
            }
        };
        self.ws2812_driver.flush()?;
        Ok(sleep)
    }
}

fn measure_text_width(font: &MonoTextStyle<Rgb888>, text: &str) -> u32 {
    font.measure_string(
        text,
        Point::zero(),
        embedded_graphics::text::Baseline::Bottom,
    )
    .bounding_box
    .size
    .width
}

fn display_anim(
    driver: &mut LedMatrix,
    anim: &mut InternalAnimation,
    state: &mut u8,
) -> Result<(Option<CurrentDisplay>, Option<u64>), Ws2812Esp32RmtDriverError> {
    match (anim, *state) {
        (InternalAnimation::Wink, 0) => {
            display_expr(driver, Expression::Wink)?;
            *state = 1;
            Ok((None, Some(180)))
        }
        (InternalAnimation::Wink, 1) => {
            display_expr(driver, Expression::EyesOpen)?;
            Ok((Some(CurrentDisplay::Expression(Expression::EyesOpen)), None))
        }
        (InternalAnimation::Wink, _) => unreachable!(),
        (
            InternalAnimation::ScrollText {
                line1,
                line2,
                width,
                speed,
            },
            offset,
        ) => {
            let text1 = Text::new(&line1, Point::new(0, 6), SMALL_TEXT);
            let text2 = Text::new(&line2, Point::new(0, 14), SMALL_TEXT);
            let mut target = driver.translated(Point::new(offset as i32, 0));
            text1.draw(&mut target)?;
            text2.draw(&mut target)?;
            let mut target = driver.translated(Point::new((offset as i32) - (*width as i32), 0));
            text1.draw(&mut target)?;
            text2.draw(&mut target)?;

            if offset == 0 {
                *state = *width;
            }
            *state -= 1;

            Ok((None, Some(*speed as _)))
        }
        (InternalAnimation::Sort(state), _) => {
            let result = state.next();
            for (i, data) in state.data.iter().enumerate() {
                Line::new(
                    Point::new(16 + (i as i32), 15),
                    Point::new(16 + (i as i32), 15 - (*data as i32)),
                )
                .into_styled(PrimitiveStyle::with_stroke(GREEN, 1))
                .draw(driver)?;
                Line::new(
                    Point::new(15 - (i as i32), 15),
                    Point::new(15 - (i as i32), 15 - (*data as i32)),
                )
                .into_styled(PrimitiveStyle::with_stroke(GREEN, 1))
                .draw(driver)?;
            }
            if result {
                state.reshuffle();
                Ok((None, Some(500)))
            } else {
                Ok((None, Some(100)))
            }
        }
    }
}

fn display_expr(driver: &mut LedMatrix, expr: Expression) -> Result<(), Ws2812Esp32RmtDriverError> {
    match expr {
        Expression::AngleEyes | Expression::Blush => {
            Image::new(&crate::image::EYE_ANGLE_LEFT, Point::new(6, 3)).draw(driver)?;
            Image::new(&crate::image::EYE_ANGLE_RIGHT, Point::new(21, 3)).draw(driver)?;
        }
        Expression::EyesOpen => {
            Image::new(&crate::image::EYE_OPEN, Point::new(5, 3)).draw(driver)?;
            Image::new(&crate::image::EYE_OPEN, Point::new(20, 3)).draw(driver)?;
        }
        Expression::Wink => {
            Image::new(&crate::image::EYE_OPEN, Point::new(5, 3)).draw(driver)?;
            Image::new(&crate::image::EYE_ANGLE_RIGHT, Point::new(21, 3)).draw(driver)?;
        }
        Expression::Eepy => {
            Image::new(&crate::image::EYE_CLOSED, Point::new(5, 10)).draw(driver)?;
            Image::new(&crate::image::EYE_CLOSED, Point::new(20, 10)).draw(driver)?;
        }
        Expression::W => {
            Image::new(&crate::image::EYE_W, Point::new(5, 6)).draw(driver)?;
            Image::new(&crate::image::EYE_W, Point::new(20, 6)).draw(driver)?;
        }
        Expression::Error => {
            Text::new("ERROR", Point::new(2, 11), BIG_TEXT).draw(driver)?;
        }
        Expression::Solver => {
            Image::new(&crate::image::EYE_OPEN, Point::new(5, 3)).draw(driver)?;
            Image::new(&crate::image::SOLVER, Point::new(17, 2)).draw(driver)?;
        }
        Expression::SolverAngry => {
            Image::new(&crate::image::EYE_ANGRY_RIGHT, Point::new(3, 3)).draw(driver)?;
            Image::new(&crate::image::SOLVER, Point::new(17, 2)).draw(driver)?;
        }
        Expression::Angry => {
            Image::new(&crate::image::EYE_ANGRY_RIGHT, Point::new(3, 3)).draw(driver)?;
            Image::new(&crate::image::EYE_ANGRY_LEFT, Point::new(19, 3)).draw(driver)?;
        }
        Expression::Question => {
            Image::new(&crate::image::EYE_OPEN, Point::new(5, 3)).draw(driver)?;
            Image::new(&crate::image::EYE_ANGRY_RIGHT, Point::new(18, 3)).draw(driver)?;
        }
        Expression::Concerned => {
            Image::new(&crate::image::EYE_ANGRY_LEFT, Point::new(4, 3)).draw(driver)?;
            Image::new(&crate::image::EYE_ANGRY_RIGHT, Point::new(18, 3)).draw(driver)?;
        }
        Expression::Happy => {
            Image::new(&crate::image::EYE_HAPPY, Point::new(5, 5)).draw(driver)?;
            Image::new(&crate::image::EYE_HAPPY, Point::new(20, 5)).draw(driver)?;
        }
    }
    if matches!(expr, Expression::Blush) {
        Image::new(&crate::image::BLUSH, Point::new(11, 3)).draw(driver)?;
    }

    Ok(())
}

fn display_text(driver: &mut LedMatrix, text: &str) -> Result<(), Ws2812Esp32RmtDriverError> {
    Text::new(text, Point::new(2, 11), SMALL_TEXT).draw(driver)?;
    Ok(())
}
