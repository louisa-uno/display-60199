use std::cmp::min;
use std::time::{Duration, Instant};
use cichlid::HSV;
use cordic::{atan2, sin};
use embedded_graphics::{
    image::ImageRaw,
    mono_font::MonoTextStyle,
    pixelcolor::{BinaryColor, Rgb888},
    prelude::*,
    primitives::{Line, PrimitiveStyle, Rectangle, Triangle},
    text::{renderer::TextRenderer, Baseline, Text},
};
use esp_idf_hal::{gpio::OutputPin, peripheral::Peripheral, rmt::RmtChannel};
use fixed::types::extra::U32;
use fixed::FixedI64;
use rand::random;
use visor_common::{Animation, AuraColor, BackgroundAnimation, ColorizerSelection, Expression, TextDecoration};
use ws2812_esp32_rmt_driver::Ws2812Esp32RmtDriverError;

use crate::colors::{BLACK, GREEN, ORANGE, PURPLE, RED, YELLOW, Blend, hsv_to_rgb, shift_color};
use crate::hsv_colors;
use crate::sensors::Sensors;

mod sort;

const DISPLAY_WIDTH: i32 = 32;
const DISPLAY_HEIGHT: i32 = 16;

type LedMatrix<'d> =
    ws2812_esp32_rmt_driver::lib_embedded_graphics::Ws2812DrawTarget<'d, ThatFuckingDisplayShape>;
struct ThatFuckingDisplayShape;
impl ws2812_esp32_rmt_driver::lib_embedded_graphics::LedPixelShape for ThatFuckingDisplayShape {
    fn size() -> Size {
        Size::new(DISPLAY_WIDTH as u32, DISPLAY_HEIGHT as u32)
    }

    fn pixel_index(point: Point) -> Option<usize> {
        // leds are apparently snaking along the display
        // pixels first increase along the first column downwards, then along the second column upwards etc.
        if point.x < 0 || point.x >= DISPLAY_WIDTH || point.y < 0 || point.y >= DISPLAY_HEIGHT {
            None
        } else {
            let prev = point.x * DISPLAY_HEIGHT;
            if point.x % 2 == 0 {
                Some((prev + point.y) as usize)
            } else {
                Some((prev + (DISPLAY_HEIGHT - 1) - point.y) as usize)
            }
        }
    }
}

/// A `Colorizer` turns binary color images into full color images.
pub trait Colorizer {
    type Color;

    fn map(&self, p: Pixel<BinaryColor>) -> Self::Color;
    fn gradient(&self, value: u8) -> Self::Color;
}

/// Draw target for `ColoredBitmap`, used to implement `Drawable` by redirecting the display.
#[derive(Debug)]
struct ColoredBitmapTarget<'a, C, D> {
    colorizer: C,
    target: &'a mut D,
}

impl<'a, C, D> Dimensions for ColoredBitmapTarget<'a, C, D>
where
    D: DrawTarget,
{
    fn bounding_box(&self) -> Rectangle { self.target.bounding_box() }
}

impl<'a, C, D> DrawTarget for ColoredBitmapTarget<'a, C, D>
where
    D: DrawTarget<Color = <C as Colorizer>::Color>,
    C: Colorizer, <C as Colorizer>::Color: PixelColor,
{
    type Color = BinaryColor;
    type Error = <D as DrawTarget>::Error;

    fn draw_iter<I: IntoIterator<Item = Pixel<BinaryColor>>>(&mut self, iter: I) ->
        Result<(), <D as DrawTarget>::Error>
    {
        self.target.draw_iter(iter.into_iter().map(|px| Pixel(px.0, self.colorizer.map(px))))
    }
}

/// This wraps one-bit `Drawable`s by assigning them a color when we draw them.
#[derive(Debug, Clone, Copy)]
struct ColoredDrawable<'a, D, C> {
    drawable: &'a D,
    colorizer: C,
}

impl<'a, D, C> ColoredDrawable<'a, D, C> {
    /// Creates a new `ColoredDrawable`.
    pub const fn new(drawable: &'a D, colorizer: C) -> Self {
        Self {
            drawable,
            colorizer,
        }
    }
}

impl<'a, D, C> Drawable for ColoredDrawable<'a, D, C>
where
    D: Drawable<Color = BinaryColor>,
    C: Colorizer + Clone, <C as Colorizer>::Color: PixelColor,
{
    type Color = C::Color;
    type Output = D::Output;

    fn draw<Display>(&self, display: &mut Display) -> Result<Self::Output, Display::Error>
    where
        Display: DrawTarget<Color = Self::Color>,
    {
        self.drawable
            .draw(&mut ColoredBitmapTarget { colorizer: self.colorizer.clone(), target: display })
    }
}

/// One-bit image that can be assigned a color.
#[derive(Debug, Clone, Copy)]
struct ColoredBitmap<'a, T, C> {
    bitmap_drawable: &'a T,
    colorizer: C,
    offset: Point,
}

impl<'a, T, C> ColoredBitmap<'a, T, C> {
    /// Creates a new `ColoredBitmap`.
    pub const fn new(bitmap_drawable: &'a T, colorizer: C, offset: Point) -> Self {
        Self {
            bitmap_drawable,
            colorizer,
            offset,
        }
    }
}

impl<'a, T, C> Drawable for ColoredBitmap<'a, T, C>
where
    T: ImageDrawable<Color = BinaryColor>,
    C: Colorizer + Clone, <C as Colorizer>::Color: PixelColor,
{
    type Color = C::Color;
    type Output = ();

    fn draw<D>(&self, display: &mut D) -> Result<Self::Output, D::Error>
    where
        D: DrawTarget<Color = Self::Color>,
    {
        self.bitmap_drawable
            .draw(&mut ColoredBitmapTarget { colorizer: self.colorizer.clone(), target: &mut display.translated(self.offset) })
    }
}

#[derive(Clone)]
struct ConstColorizer<C> {
    on: C,
    off: C,
}

impl<C> Colorizer for ConstColorizer<C>
where
    C: PixelColor + Blend,
{
    type Color = C;

    fn map(&self, px: Pixel<BinaryColor>) -> C {
        if px.1.is_on() { self.on } else { self.off }
    }

    fn gradient(&self, value: u8) -> C {
        self.off.blend(&self.on, value)
    }
}

/// Colorizer that maps each on or off pixel to each respective color.
pub fn colorize_const<C>(on: C, off: C) -> impl Colorizer<Color = C> + Clone
where
    C: PixelColor + Blend,
{
    ConstColorizer { on: on, off: off }
}

#[derive(Clone)]
struct FadeIn<C> {
    colorizer: C,
    intensity: u8,
}

impl<C> Colorizer for FadeIn<C>
where
    C: Colorizer<Color = Rgb888>
{
    type Color = Rgb888;

    fn map(&self, px: Pixel<BinaryColor>) -> Self::Color {
        let color = self.colorizer.map(px);
        Rgb888::new(
            // The high byte of multiplication is a convenient interpolation on the scale [0, 256[.
            (color.r().widening_mul(self.intensity)).1,
            (color.g().widening_mul(self.intensity)).1,
            (color.b().widening_mul(self.intensity)).1,
        )
    }

    fn gradient(&self, value: u8) -> Self::Color {
        let color = self.colorizer.gradient(value);
        Rgb888::new(
            // The high byte of multiplication is a convenient interpolation on the scale [0, 256[.
            (color.r().widening_mul(self.intensity)).1,
            (color.g().widening_mul(self.intensity)).1,
            (color.b().widening_mul(self.intensity)).1,
        )
    }
}

/// Colorizer that fades in from black to full color.
pub fn fade_in<C>(colorizer: C, intensity: u8) -> impl Colorizer<Color = Rgb888> + Clone
where
    C: Colorizer<Color = Rgb888> + Clone,
{
    FadeIn { colorizer: colorizer, intensity: intensity }
}

#[derive(Clone)]
struct Rainbow {
}

impl Colorizer for Rainbow
{
    type Color = Rgb888;

    fn map(&self, px: Pixel<BinaryColor>) -> Self::Color {
        if px.1.is_on() {
            let pos = px.0;
            let hue = pos.x * 24 + pos.y * 8;
            let hue = (hue % 256) as u8;
            hsv_to_rgb(cichlid::HSV::new(hue, 255, 255))
        } else {
            BLACK
        }
    }

    fn gradient(&self, hue: u8) -> Self::Color {
        hsv_to_rgb(cichlid::HSV::new(hue, 255, 255))
    }
}


/// Colorizer that maps each on or off pixel to each respective color.
pub const fn colorize_rainbow() -> impl Colorizer<Color = Rgb888> + Clone {
    Rainbow { }
}

impl Colorizer for ColorizerSelection {
    type Color = Rgb888;

    fn map(&self, pixel: Pixel<BinaryColor>) -> Self::Color {
         match self {
            ColorizerSelection::Green => colorize_const(GREEN, BLACK).map(pixel),
            ColorizerSelection::Purple => colorize_const(PURPLE, BLACK).map(pixel),
            ColorizerSelection::Red => colorize_const(RED, BLACK).map(pixel),
            ColorizerSelection::Rainbow => colorize_rainbow().map(pixel),
        }
    }

    fn gradient(&self, hue: u8) -> Self::Color {
         match self {
            ColorizerSelection::Green => colorize_const(GREEN, BLACK).gradient(hue),
            ColorizerSelection::Purple => colorize_const(PURPLE, BLACK).gradient(hue),
            ColorizerSelection::Red => colorize_const(RED, BLACK).gradient(hue),
            ColorizerSelection::Rainbow => colorize_rainbow().gradient(hue),
        }
    }
}

pub const SMALL_TEXT: MonoTextStyle<BinaryColor> =
    MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_5X7, BinaryColor::On);
pub const BIG_TEXT: MonoTextStyle<BinaryColor> =
    MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_6X13, BinaryColor::On);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootState {
    Sort(self::sort::Sort, Duration),
    TransformTriangle,
    FadeInCarbo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InternalAnimation {
    Wink,
    ScrollText {
        line: String,
        width: u8,
        speed: u8,
    },
    ScrollTwoLines {
        line1: String,
        line2: String,
        width: u8,
        speed: u8,
    },
    Boot(BootState),
    Cyclon {
        wait_interval: u8,
        scroll_speed: u8,
    },
    Sort(self::sort::Sort, Duration),
    BadApple,
    GeigerCounter,
    Spiral,
    Bright,
}

#[derive(Clone, PartialEq)]
enum Background {
    Matrix(Vec<Pixel<Rgb888>>, Instant, AuraColor),
    PrideFlags,
    SineWave(Instant, i32),
}

fn alive(px: Pixel<Rgb888>) -> bool {
    px.0.x >= 0 && px.0.x < DISPLAY_WIDTH
    && px.0.y >= 0 && px.0.y < DISPLAY_HEIGHT
    && px.1 != BLACK
}

fn fade(color: Rgb888, steps: u8) -> Rgb888 {
    Rgb888::new(color.r() >> steps, color.g() >> steps, color.b() >> steps)
}

fn derive_color_from_aura(base: AuraColor, pos: Point) -> HSV {
    let mut offset = pos.x + pos.y;
    match base {
            AuraColor::Pride => {
                // This is for wrapping around the NB flag from horizontal on the top to vertical
                // on the right side.
                if offset >= DISPLAY_WIDTH {
                    offset = 31 - (offset - 31);
                }
                if offset < 3 {
                    hsv_colors::TRANS_BLUE
                } else if offset < 6 {
                    hsv_colors::TRANS_PINK
                } else if offset < 10 {
                    hsv_colors::TRANS_WHITE
                } else if offset < 13 {
                    hsv_colors::TRANS_PINK
                } else if offset < 16 {
                    hsv_colors::TRANS_BLUE
                } else if offset < 16 + 4 {
                    hsv_colors::NB_BLACK
                } else if offset < 16 + 8 {
                    hsv_colors::NB_PURPLE
                } else if offset < 16 + 12 {
                    hsv_colors::NB_WHITE
                } else { // if offset < 16 + 16
                    hsv_colors::NB_YELLOW
                }
            }

            AuraColor::White => hsv_colors::WHITE,
            AuraColor::Pink => hsv_colors::PINK,
            AuraColor::Red => hsv_colors::RED,
            AuraColor::Orange => hsv_colors::ORANGE,
            AuraColor::Yellow => hsv_colors::YELLOW,
            AuraColor::Green => hsv_colors::GREEN,
            AuraColor::Cyan => hsv_colors::CYAN,
            AuraColor::Blue => hsv_colors::BLUE,
            AuraColor::Purple => hsv_colors::PURPLE,
            AuraColor::Brown => hsv_colors::BROWN,

            AuraColor::Black => hsv_colors::BLACK,

            AuraColor::Rainbow => HSV::new((offset as u8) << 4, 255, 255),

            AuraColor::TransBlue => hsv_colors::TRANS_BLUE,
            AuraColor::TransPink => hsv_colors::TRANS_PINK,
    }
}

fn render_matrix(driver: &mut LedMatrix, data: &mut Vec<Pixel<Rgb888>>, base: AuraColor, next_update: &mut Instant, when: Instant) -> Result<Option<Duration>, Ws2812Esp32RmtDriverError> {
    let update = *next_update <= when;

    let timestep = Duration::from_millis(100);
    if update {
        *next_update += timestep;
    }
    for point in data.iter_mut() {
        let mut px = point.clone();
        while alive(px) {
            px.1 = fade(px.1, 1);
            px.draw(driver)?;
            px.0.y -= 1;
        }

        if update && alive(*point) {
            if random::<u8>() % 8 == 0 {
                point.0.y += 1;
            }
        } else {
            if update && random::<u8>() % 32 == 0 {
                point.0.x = (random::<u8>() % (DISPLAY_WIDTH as u8)) as i32;
                point.0.y = 0;
                point.1 = hsv_to_rgb(shift_color(derive_color_from_aura(base, point.0)));
            }
        }
    }
    Ok(Some(*next_update - when))
}

fn render_pride_flags(driver: &mut LedMatrix, base: AuraColor) -> Result<Option<Duration>, Ws2812Esp32RmtDriverError> {
    for y in 0..DISPLAY_HEIGHT {
        let pt = Point::new(0, y);
        Pixel(pt, hsv_to_rgb(derive_color_from_aura(base, pt))).draw(driver)?;

        let pt = Point::new(DISPLAY_WIDTH-1, y);
        Pixel(pt, hsv_to_rgb(derive_color_from_aura(base, pt))).draw(driver)?;
    }
    Ok(None)
}

/// x / x_scale should be one period.
fn sin_approx(x: i32, x_scale: i32, y_scale: i32) -> i32 {
    // Rescale x so a period is between 0 and 2 pi
    let rescaled_x = FixedI64::<U32>::from_num(x) / FixedI64::<U32>::from_num(x_scale) * FixedI64::TAU;
    (sin(rescaled_x) * FixedI64::<U32>::from_num(y_scale)).to_num()
}

/// Convert a volume measurement to the amplitude of a sine wave.
/// In our case: 50-200 are reasonable levels for background noise.
/// 500-2000 for speaking.
fn sound_amplitude(volume: u16) -> u16 {
    min((volume.saturating_sub(200)) / 100 + 2, (DISPLAY_HEIGHT / 2) as u16)
}

fn render_sine_wave(driver: &mut LedMatrix, base: AuraColor, start: Instant, when: Instant, amplitude: i32) -> Result<Option<Duration>, Ws2812Esp32RmtDriverError> {
    for x in 0..DISPLAY_WIDTH {
        let y = sin_approx(x * 200 - (when - start).as_millis() as i32, DISPLAY_WIDTH / 2 * 200, amplitude) + DISPLAY_HEIGHT/2;
        let pt = Point::new(x, y);
        Pixel(pt, hsv_to_rgb(derive_color_from_aura(base, pt))).draw(driver)?;
    }

    Ok(Some(Duration::from_millis(100)))
}

impl Background {
    pub fn new_matrix(base: AuraColor) -> Self {
        Background::Matrix(vec![Pixel(Point::zero(), BLACK); 48], Instant::now(), base)
    }
    pub fn new_sine_wave() -> Self {
        Background::SineWave(Instant::now(), 2)
    }

    pub fn render(&mut self, driver: &mut LedMatrix, sensors: &Sensors, base: AuraColor) -> Result<Option<Duration>, Ws2812Esp32RmtDriverError> {
        match self {
            Background::Matrix(ref mut data, ref mut next_update, ref base) => render_matrix(driver, data, *base, next_update, sensors.timer),
            Background::PrideFlags => render_pride_flags(driver, base),
            Background::SineWave(ref start, ref mut amplitude) => {
                let goal_amplitude = sound_amplitude(sensors.volume) as i32;
                if goal_amplitude > *amplitude {
                    *amplitude += 1;
                } else if goal_amplitude < *amplitude {
                    *amplitude -= 1;
                }
                render_sine_wave(driver, base, *start, sensors.timer, *amplitude)
            },
        }
    }
    fn set_base(&mut self, new_base: AuraColor) {
        match self {
            Background::Matrix(_, _, base) => { *base = new_base; },
            _ => {},
        }
    }
    fn count_event(&mut self) {
        match self {
            Background::Matrix(ref mut data, _, base) => {
                for point in data.iter_mut() {
                    if !alive(*point) {
                        point.0.x = (random::<u8>() % (DISPLAY_WIDTH as u8)) as i32;
                        point.0.y = 0;
                        point.1 = hsv_to_rgb(derive_color_from_aura(*base, point.0));
                        break;
                    }
                }
            }
            _ => {}, // TODO: interesting features here?
        }
    }
}

#[derive(Clone, PartialEq)]
enum CurrentDisplay {
    Expression(Expression),
    Animation(InternalAnimation, Instant),
    Text(MonoTextStyle<'static, BinaryColor>, String),
    TextTwoLines(MonoTextStyle<'static, BinaryColor>, String, String),
}

pub struct Display<'d> {
    ws2812_driver: LedMatrix<'d>,
    aura: AuraColor,
    background: Background,
    current_display: CurrentDisplay,
    colorizer: ColorizerSelection,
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
            colorizer: ColorizerSelection::Green,
            aura: AuraColor::Rainbow,
            background: Background::new_sine_wave(),
        })
    }

    pub fn set_brightness(&mut self, brightness: u8) {
        self.ws2812_driver.set_brightness(brightness);
    }

    pub fn expression(&mut self, expression: Expression) {
        self.current_display = CurrentDisplay::Expression(expression);
    }

    pub fn background(&mut self, anim: BackgroundAnimation) {
        let bg = match anim {
            BackgroundAnimation::Matrix => Background::new_matrix(self.aura),
            BackgroundAnimation::PrideFlags => Background::PrideFlags,
            BackgroundAnimation::SineWave => Background::new_sine_wave(),
        };
        self.background = bg;
    }

    pub fn color(&mut self, color: ColorizerSelection) {
        self.colorizer = color;
    }

    pub fn count_event(&mut self) {
        self.background.count_event();
    }

    pub fn set_aura_color(&mut self, color: AuraColor) {
        self.background.set_base(color);
        self.aura = color;
    }

    pub fn animation(&mut self, animation: Animation) {
        let anim = match animation {
            Animation::Awawawa => InternalAnimation::ScrollTwoLines {
                line1: "awawawaw".into(),
                line2: "wawawawa".into(),
                width: 40,
                speed: 40,
            },
            Animation::Wink => InternalAnimation::Wink,
            Animation::Bubblesort => InternalAnimation::Sort(self::sort::Sort::new_bubble(), Duration::ZERO),
            Animation::Quicksort => InternalAnimation::Sort(self::sort::Sort::new_quick(), Duration::ZERO),
            Animation::Cyclon => InternalAnimation::Cyclon {
                wait_interval: 110,
                scroll_speed: 1,
            },
            Animation::BadApple => InternalAnimation::BadApple,
            Animation::Boot => InternalAnimation::Boot(BootState::Sort(self::sort::Sort::new_bubble(), Duration::ZERO)),
            Animation::GeigerCounter => InternalAnimation::GeigerCounter,
            Animation::Spiral => InternalAnimation::Spiral,
            Animation::Bright => InternalAnimation::Bright,
        };
        self.current_display = CurrentDisplay::Animation(anim, Instant::now());
    }

    fn fits_on_screen<T : TextRenderer>(&self, font: &T, text: &str) -> bool {
        let screen_size = self.ws2812_driver.size();
        let text_size = measure_text_dimensions(font, text);
        log::info!("screen size: {screen_size}, text size: {text_size}");
        return text_size.width <= screen_size.width && text_size.height <= screen_size.height;
    }

    fn optimize_text(&mut self, text: String) -> CurrentDisplay {
        if self.fits_on_screen(&BIG_TEXT, &text) {
            return CurrentDisplay::Text(BIG_TEXT, text);
        }
        if self.fits_on_screen(&SMALL_TEXT, &text) {
            return CurrentDisplay::Text(SMALL_TEXT, text);
        }
        //
        // Try two lines of small text.
        let middle = text.floor_char_boundary(text.chars().count() / 2);
        let (top_text, bottom_text) = text.split_at(middle);
        if self.fits_on_screen(&SMALL_TEXT, top_text) && self.fits_on_screen(&SMALL_TEXT, bottom_text) {
            return CurrentDisplay::TextTwoLines(SMALL_TEXT, top_text.to_string(), bottom_text.to_string());
        }

        self.scroll_text(text, 100)
    }

    pub fn text(&mut self, deco: TextDecoration, text: String) {
        self.current_display = match deco {
            TextDecoration::Standard => self.optimize_text(text),
        }
    }

    pub fn internal_animation(&mut self, anim: InternalAnimation) {
        self.current_display = CurrentDisplay::Animation(anim, Instant::now());
    }

    fn scroll_text<S: Into<String>>(&mut self, line: S, speed: u8) -> CurrentDisplay {
        let line = line.into();
        let width = measure_text_width(&SMALL_TEXT, &line)
            + SMALL_TEXT.font.character_size.width * 3;
        CurrentDisplay::Animation(
            InternalAnimation::ScrollText {
                line,
                width: width as _,
                speed: speed,
            },
            Instant::now(),
        )
    }

    pub fn render(&mut self, sensors: &Sensors) -> Result<Option<Duration>, Ws2812Esp32RmtDriverError> {
        let target = &mut self.ws2812_driver;
        target.clear(BLACK)?;

        let bg_sleep = self.background.render(target, sensors, self.aura)?;
        let fg_sleep = match &mut self.current_display {
            CurrentDisplay::Expression(expr) => {
                display_expr(target, *expr, self.colorizer)?;
                None
            }
            CurrentDisplay::Animation(anim, from_when) => {
                let (next_state, sleep) = display_anim(&mut self.ws2812_driver, anim, sensors.timer - *from_when, sensors, self.colorizer)?;
                if let Some(next_state) = next_state {
                    self.current_display = next_state;
                }
                sleep
            }
            CurrentDisplay::Text(font, text) => {
                display_text(&mut self.ws2812_driver, text, *font, self.colorizer)?;
                None
            }
            CurrentDisplay::TextTwoLines(font, top_text, bottom_text) => {
                display_text_two_lines(&mut self.ws2812_driver, top_text, bottom_text, *font, self.colorizer)?;
                None
            }
        };
        self.ws2812_driver.flush()?;
        // Sleep the minimum of `bg_sleep` and `fg_sleep`, whichever is set.
        Ok(match (bg_sleep, fg_sleep) {
            (Some(bg), Some(fg)) => { Some(min(bg, fg)) }
            (None, fg) => { fg }
            (bg, None) => { bg }
        })
    }
}

fn measure_text_dimensions<T: TextRenderer>(font: &T, text: &str) -> Size {
    font.measure_string(
        text,
        Point::zero(),
        embedded_graphics::text::Baseline::Bottom,
    )
    .bounding_box
    .size
}

fn measure_text_width<T: TextRenderer>(font: &T, text: &str) -> u32 {
    measure_text_dimensions(font, text).width
}

fn display_sort_state<C : Colorizer<Color = Rgb888> + Clone>(
    driver: &mut LedMatrix,
    state: &self::sort::Sort,
    color: C,
) -> Result<(), Ws2812Esp32RmtDriverError> {
    for (i, data) in state.data.iter().enumerate() {
        colorized(color.clone(), &Line::new(
            Point::new(31 - (i as i32), 15),
            Point::new(31 - (i as i32), 15 - (*data as i32)),
        )
        .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)))
        .draw(driver)?;
        colorized(color.clone(), &Line::new(
            Point::new(0 + (i as i32), 15),
            Point::new(0 + (i as i32), 15 - (*data as i32)),
        )
        .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)))
        .draw(driver)?;
    }
    Ok(())
}

fn display_anim<C : Colorizer<Color = Rgb888> + Clone>(
    driver: &mut LedMatrix,
    anim: &mut InternalAnimation,
    since_start: Duration,
    sensors: &Sensors,
    color: C,
) -> Result<(Option<CurrentDisplay>, Option<Duration>), Ws2812Esp32RmtDriverError> {
    match anim {
        InternalAnimation::Wink => {
            let length = Duration::from_millis(500);
            if since_start < length {
                display_expr(driver, Expression::Wink, color)?;
                Ok((None, Some(length - since_start)))
            } else {
                display_expr(driver, Expression::EyesOpen, color)?;
                Ok((Some(CurrentDisplay::Expression(Expression::EyesOpen)), None))
            }
        }
        InternalAnimation::Bright => {
            let period = Duration::from_millis(200);
            let phase = since_start.as_millis() % period.as_millis();
            let expression = if phase < (period.as_millis() / 2) {
                Expression::Bright1
            } else {
                Expression::Bright2
            };
            display_expr(driver, expression, color)?;
            Ok((None, Some(Duration::from_millis(50))))
        }
        InternalAnimation::ScrollText {
            line,
            width,
            speed,
        } => {
            let offset : i32 = (*width as i32) - ((since_start.as_millis() as i32 / *speed as i32) % (*width) as i32);
            let text = Text::new(&line, Point::new(0, 10), SMALL_TEXT);
            let mut target = driver.translated(Point::new(offset as i32, 0));
            colorized(color.clone(), &text).draw(&mut target)?;
            let mut target = driver.translated(Point::new((offset as i32) - (*width as i32), 0));
            colorized(color, &text).draw(&mut target)?;

            Ok((None, Some(Duration::from_millis(*speed as _))))
        }
        InternalAnimation::ScrollTwoLines {
            line1,
            line2,
            width,
            speed,
        } => {
            let offset : i32 = (*width as i32) - ((since_start.as_millis() as i32 / *speed as i32) % (*width) as i32);
            let text1 = Text::new(&line1, Point::new(0, 6), SMALL_TEXT);
            let text2 = Text::new(&line2, Point::new(0, 14), SMALL_TEXT);
            let mut target = driver.translated(Point::new(offset as i32, 0));
            colorized(color.clone(), &text1).draw(&mut target)?;
            colorized(color.clone(), &text2).draw(&mut target)?;
            let mut target = driver.translated(Point::new((offset as i32) - (*width as i32), 0));
            colorized(color.clone(), &text1).draw(&mut target)?;
            colorized(color.clone(), &text2).draw(&mut target)?;

            Ok((None, Some(Duration::from_millis(*speed as _))))
        }
        InternalAnimation::Cyclon { wait_interval, scroll_speed, } => {
            let width: i32 = DISPLAY_WIDTH;
            let offset: i32 = width - ((since_start.as_millis() as i32 * *scroll_speed as i32 / *wait_interval as i32) % (width * 2));
            colored_image(RED, &crate::image::EYE_SOLID, Point::new(offset.abs(), 5)).draw(driver)?;
            Ok((None, Some(Duration::from_millis(*wait_interval as _))))
        }
        InternalAnimation::Sort(state, next_step) => {
            display_sort_state(driver, state, color)?;

            if since_start > *next_step {
                if state.done() {
                    state.reshuffle();
                } else {
                    state.next();
                }
                if state.done() {
                    *next_step += Duration::from_millis(500);
                } else {
                    *next_step += Duration::from_millis(100);
                }
            }
            if *next_step > since_start {
                Ok((None, Some(*next_step - since_start)))
            } else {
                Ok((None, Some(Duration::ZERO)))
            }
        }
        InternalAnimation::Boot(BootState::Sort(state, next_step)) => {
            display_sort_state(driver, state, color)?;

            // Advance only if the since_start since previous step is over the wait since_start.
            if since_start > *next_step {
                if state.done() {
                    return Ok((Some(CurrentDisplay::Animation(InternalAnimation::Boot(BootState::TransformTriangle), Instant::now())), Some(Duration::from_millis(100))))
                } else {
                    state.next();
                }
                *next_step += Duration::from_millis(100);
            }
            if *next_step > since_start {
                Ok((None, Some(*next_step - since_start)))
            } else {
                Ok((None, Some(Duration::ZERO)))
            }
        }
        InternalAnimation::Boot(BootState::TransformTriangle) => {
            let length = Duration::from_millis(3000);
            // Distance travelled on a scale of 0 to 256.
            let distance: i32 = (since_start.as_millis() * 256 / length.as_millis()) as _;

            let top = Point::new(15, 0 + (distance * 3) / 256);
            let left = Point::new(0 + (distance * 11) / 256, 15 - (distance * 4) / 256);
            let right = Point::new(31 - (distance * 11) / 256, 15 - (distance * 4) / 256);
            colorized(color,
                &Triangle::new(top, left, right)
                    .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)))
                .draw(driver)?;
            if since_start >= length {
                Ok((Some(CurrentDisplay::Animation(InternalAnimation::Boot(BootState::FadeInCarbo), Instant::now())), Some(Duration::from_millis(100))))
            } else {
                Ok((None, Some(Duration::from_millis(100))))
            }
        }
        InternalAnimation::Boot(BootState::FadeInCarbo) => {
            let length = Duration::from_millis(3000);
            let elapsed: u8 = (since_start.as_millis() * 256 / length.as_millis()) as _;

            let top = Point::new(15, 3);
            let left = Point::new(11, 11);
            let right = Point::new(19, 11);
            colorized_image(fade_in(color.clone(), elapsed), &crate::image::CARBO, Point::new(8, 1)).draw(driver)?;
            colorized(color,
                &Triangle::new(top, left, right)
                    .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)))
                .draw(driver)?;
            if since_start >= length {
                Ok((Some(CurrentDisplay::Expression(Expression::Carbo)), Some(Duration::from_millis(100))))
            } else {
                Ok((None, Some(Duration::from_millis(100))))
            }
        }
        InternalAnimation::BadApple => {
            let ms_per_frame: u32 = 1000 / 30;
            let frame = (since_start.as_millis() as u32 / ms_per_frame) % crate::image::apple::FRAMES.len() as u32;
            colorized_image(
                color,
                crate::image::apple::FRAMES[frame as usize],
                Point::new(5, 0),
            ).draw(driver)?;
            Ok((None, Some(Duration::from_millis(ms_per_frame.into()))))
        }
        InternalAnimation::GeigerCounter => {
            let mBq = sensors.mBq();
            // < 1000 mBq fits on one line;
            // < 1000_000 mBq fits on two lines.
            if mBq < 1000 {
                let text = format!("{}mBq", mBq);
                display_text(driver, &text, SMALL_TEXT, color)?;
            } else if mBq < 1000_000 {
                let text = format!("{}", mBq);
                display_text_two_lines(driver, &text, "mBq", SMALL_TEXT, color)?;
            } else { // if mBq < 1000_000_000 {
                let text = format!("{}", mBq / 1000_000);
                display_text_two_lines(driver, &text, "kBq", SMALL_TEXT, color)?;
            }

            // Rely on the counter interrupt to wake up the display.
            Ok((None, None))
        }
        InternalAnimation::Spiral => {
            for x in 0..DISPLAY_WIDTH {
                for y in 0..DISPLAY_HEIGHT {
                    let pt = Point::new(x, y);
                    let ox = x - DISPLAY_WIDTH / 2;
                    let oy = y - DISPLAY_HEIGHT / 2;
                    let r2 = FixedI64::<U32>::from_num((ox * ox + oy * oy).isqrt());
                    let theta = atan2(FixedI64::<U32>::from_num(oy), FixedI64::<U32>::from_num(ox));

                    let arm_count = 6;
                    let arm_width_factor = 3;
                    let rotation_factor = -200;
                    let gradient_frac = sin(
                        theta * arm_count +
                        r2 / arm_width_factor +
                        FixedI64::<U32>::from_num(since_start.as_millis() as u32) / rotation_factor
                    );
                    let gradient_full = ((gradient_frac + FixedI64::<U32>::from_num(1)) * 128).saturating_to_num::<u8>();

                    Pixel(pt, color.gradient(gradient_full)).draw(driver)?;
                }
            }
            Ok((None, Some(Duration::from_millis(100))))
        }
    }
}

fn colorized<'a, C, D>(colorizer: C, image: &'a D) -> ColoredDrawable<'a, D, C> where
    C: Colorizer<Color = Rgb888> + Clone,
    D: Drawable<Color = BinaryColor>,
{
    ColoredDrawable::new(image, colorizer)
}

/// This one must special-case `colorized` to `ImageDrawable`s rather than `Drawable`s...
fn colorized_image<'a, C>(colorizer: C, image: &'a ImageRaw<'a, BinaryColor>, p: Point) -> ColoredBitmap<'a, ImageRaw<'a, BinaryColor>, C> where
    C: Colorizer<Color = Rgb888> + Clone,
{
    ColoredBitmap::new(image, colorizer, p)
}

fn colored_image<'a>(color: Rgb888, image: &'a ImageRaw<'a, BinaryColor>, p: Point) -> ColoredBitmap<'a, ImageRaw<'a, BinaryColor>, impl Colorizer<Color = Rgb888> + Clone> {
    colorized_image(colorize_const(color, BLACK), image, p)
}

fn bicolored_image<'a>(fg_color: Rgb888, bg_color: Rgb888, image: &'a ImageRaw<'a, BinaryColor>, p: Point) -> ColoredBitmap<'a, ImageRaw<'a, BinaryColor>, impl Colorizer<Color = Rgb888> + Clone> {
    colorized_image(colorize_const(fg_color, bg_color), image, p)
}

fn display_expr<C: Colorizer<Color = Rgb888> + Clone>(driver: &mut LedMatrix, expr: Expression, color: C) -> Result<(), Ws2812Esp32RmtDriverError> {
    match expr {
        Expression::AngleEyes | Expression::Blush => {
            colorized_image(color.clone(), &crate::image::EYE_ANGLE_LEFT, Point::new(6, 3)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::EYE_ANGLE_RIGHT, Point::new(21, 3)).draw(driver)?;
        }
        Expression::EyesOpen => {
            colorized_image(color.clone(), &crate::image::EYE_OPEN, Point::new(5, 3)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::EYE_OPEN, Point::new(20, 3)).draw(driver)?;
        }
        Expression::Wink => {
            colorized_image(color.clone(), &crate::image::EYE_OPEN, Point::new(5, 3)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::EYE_ANGLE_RIGHT, Point::new(21, 3)).draw(driver)?;
        }
        Expression::Eepy => {
            colorized_image(color.clone(), &crate::image::EYE_CLOSED, Point::new(5, 10)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::EYE_CLOSED, Point::new(20, 10)).draw(driver)?;
        }
        Expression::W => {
            colorized_image(color.clone(), &crate::image::EYE_W, Point::new(5, 6)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::EYE_W, Point::new(20, 6)).draw(driver)?;
        }
        Expression::Error => {
            colorized(colorize_const(RED, BLACK), &Text::new("ERROR", Point::new(2, 11), BIG_TEXT)).draw(driver)?;
        }
        Expression::Solver => {
            colorized_image(color.clone(), &crate::image::EYE_OPEN, Point::new(5, 3)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::SOLVER, Point::new(17, 2)).draw(driver)?;
        }
        Expression::SolverAngry => {
            colorized_image(color.clone(), &crate::image::EYE_ANGRY_RIGHT, Point::new(3, 3)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::SOLVER, Point::new(17, 2)).draw(driver)?;
        }
        Expression::Angry => {
            colorized_image(color.clone(), &crate::image::EYE_ANGRY_RIGHT, Point::new(3, 3)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::EYE_ANGRY_LEFT, Point::new(19, 3)).draw(driver)?;
        }
        Expression::Question => {
            colorized_image(color.clone(), &crate::image::EYE_OPEN, Point::new(5, 3)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::EYE_ANGRY_RIGHT, Point::new(18, 3)).draw(driver)?;
        }
        Expression::Concerned => {
            colorized_image(color.clone(), &crate::image::EYE_ANGRY_LEFT, Point::new(4, 3)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::EYE_ANGRY_RIGHT, Point::new(18, 3)).draw(driver)?;
        }
        Expression::Happy => {
            colorized_image(color.clone(), &crate::image::EYE_HAPPY, Point::new(5, 5)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::EYE_HAPPY, Point::new(20, 5)).draw(driver)?;
        }
        Expression::Dollcode44203 => {
            colorized_image(color.clone(), &crate::image::DOLLCODE, Point::new(1, 4)).draw(driver)?;
        }
        Expression::Carbo => {
            colorized_image(color.clone(), &crate::image::CARBO, Point::new(8, 1)).draw(driver)?;
        }
        Expression::UwU => {
            colorized_image(color.clone(), &crate::image::UWU, Point::new(0, 0)).draw(driver)?;
        }
        Expression::OwO => {
            colorized_image(color.clone(), &crate::image::OWO, Point::new(0, 0)).draw(driver)?;
        }
        Expression::Neocat => {
            bicolored_image(BLACK, YELLOW, &crate::image::NEOCAT, Point::new(0, 0)).draw(driver)?;
        }
        Expression::Neofox => {
            bicolored_image(BLACK, ORANGE, &crate::image::NEOFOX, Point::new(0, 0)).draw(driver)?;
        }
        Expression::Bright1 => {
            // All leds should be on on both led panels
            colorized_image(color.clone(), &crate::image::BRIGHT, Point::new(0, 0)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::BRIGHT, Point::new(16, 0)).draw(driver)?;
        }
        Expression::Bright2 => {
            // All leds should be on on both led panels
            colorized_image(color.clone(), &crate::image::BRIGHT, Point::new(0, -2)).draw(driver)?;
            colorized_image(color.clone(), &crate::image::BRIGHT, Point::new(16, -2)).draw(driver)?;
        }
    }
    if matches!(expr, Expression::Blush) {
        colored_image(RED, &crate::image::BLUSH, Point::new(11, 3)).draw(driver)?;
    }

    Ok(())
}

/// Find a point so the text fits nicely in the given screen size.
fn center_point<T: TextRenderer>(screen_size: &Size, text: &str, font: &T) -> Point {
    let text_size = measure_text_dimensions(font, text);
    if text_size.width > screen_size.width || text_size.height > screen_size.height {
        // Prefer to overflow the text to the bottom right.
        Point::new(0, 0)
    } else {
        Point::new(((screen_size.width - text_size.width) / 2) as i32, ((screen_size.height - text_size.height) / 2) as i32)
    }
}

fn display_text<T, C>(driver: &mut LedMatrix, text: &str, font: T, color: C) -> Result<(), Ws2812Esp32RmtDriverError> 
where
    T: TextRenderer<Color = BinaryColor>,
    C: Colorizer<Color = Rgb888> + Clone,
{
    colorized(color, &Text::with_baseline(text, center_point(&driver.size(), text, &font), font, Baseline::Top)).draw(driver)?;
    Ok(())
}

fn display_text_two_lines<T, C>(driver: &mut LedMatrix, top_text: &str, bottom_text: &str, font: T, color: C) -> Result<(), Ws2812Esp32RmtDriverError> 
where
    T: TextRenderer<Color = BinaryColor> + Clone,
    C: Colorizer<Color = Rgb888> + Clone,
{
    let mut half_size = driver.size();
    half_size.height /= 2;
    colorized(color.clone(), &Text::with_baseline(top_text, center_point(&half_size, top_text, &font), font.clone(), Baseline::Top)).draw(driver)?;
    colorized(color.clone(), &Text::with_baseline(bottom_text, center_point(&half_size, bottom_text, &font) + Point::new(0, half_size.height as i32), font, Baseline::Top)).draw(driver)?;
    Ok(())
}
