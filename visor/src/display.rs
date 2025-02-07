use std::cmp::min;
use embedded_graphics::{
    image::{ImageRaw},
    mono_font::MonoTextStyle,
    pixelcolor::{BinaryColor, Rgb888},
    prelude::*,
    primitives::{Line, PrimitiveStyle, Rectangle, Triangle},
    text::{renderer::TextRenderer, Baseline, Text},
};
use esp_idf_hal::{gpio::OutputPin, peripheral::Peripheral, rmt::RmtChannel};
use rand::random;
use visor_common::{Animation, ColorizerSelection, Expression, TextDecoration};
use ws2812_esp32_rmt_driver::Ws2812Esp32RmtDriverError;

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
struct MapColorizer<C, F>
where
    F: Fn(Pixel<BinaryColor>) -> C,
{
    map: F,
}

impl<C, F> Colorizer for MapColorizer<C, F>
where
    C: PixelColor,
    F: Fn(Pixel<BinaryColor>) -> C,
{
    type Color = C;

    fn map(&self, pixel: Pixel<BinaryColor>) -> C {
        (self.map)(pixel)
    }
}

pub const BLACK: Rgb888 = Rgb888::BLACK;
pub const GREEN: Rgb888 = Rgb888::new(0x04, 0x42, 0x03);
pub const PURPLE: Rgb888 = Rgb888::new(0x44, 0x07, 0x29);
pub const RED: Rgb888 = Rgb888::RED;

/// Colorizer that maps each on or off pixel to each respective color.
pub fn colorize_const<C>(on: C, off: C) -> impl Colorizer<Color = C> + Clone
where
    C: PixelColor,
{
    MapColorizer { map: move |px| if px.1.is_on() { on } else { off } }
}

/// Colorizer that fades in from black to full color.
pub fn fade_in<C>(colorizer: C, intensity: u8) -> impl Colorizer<Color = Rgb888> + Clone
where
    C: Colorizer<Color = Rgb888> + Clone,
{
    MapColorizer { map: move |px| {
        let color = colorizer.map(px);
        Rgb888::new(
            // The high byte of multiplication is a convenient interpolation on the scale [0, 256[.
            (color.r().widening_mul(intensity)).1,
            (color.g().widening_mul(intensity)).1,
            (color.b().widening_mul(intensity)).1,
        )
    }}
}

fn hsv_to_rgb(h: u8, s: u8, v: u8) -> cichlid::ColorRGB {
    let hsv = cichlid::HSV::new(h, s, v);
    hsv.to_rgb_rainbow()
}

pub const RAINBOW_COLORS: [Rgb888; 6] = [
    Rgb888::new(0xff, 0x00, 0x00),
    Rgb888::new(0xff, 0x8e, 0x00),
    Rgb888::new(0xff, 0xff, 0x00),
    Rgb888::new(0x00, 0x8e, 0x00),
    Rgb888::new(0x40, 0x00, 0x98),
    Rgb888::new(0x8e, 0x00, 0x8e),
];
/// Colorizer that maps each on or off pixel to each respective color.
pub const fn colorize_rainbow() -> impl Colorizer<Color = Rgb888> + Clone {
    MapColorizer { map: move |px|
        if px.1.is_on() {
            let pos = px.0;
            let hue = pos.x * 24 + pos.y * 8;
            let hue = (hue % 256) as u8;
            let mut rgb = hsv_to_rgb(hue, 255, 255);
            // make sure the rainbow fits into max values
            rgb.scale_from_other(cichlid::ColorRGB::new(Rgb888::MAX_R, Rgb888::MAX_G, Rgb888::MAX_B));
            Rgb888::new(rgb.r, rgb.g, rgb.b)
        } else {
            BLACK
        }
    }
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
}

pub const SMALL_TEXT: MonoTextStyle<BinaryColor> =
    MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_5X7, BinaryColor::On);
pub const BIG_TEXT: MonoTextStyle<BinaryColor> =
    MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_6X13, BinaryColor::On);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootState {
    Sort(self::sort::Sort),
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
    Sort(self::sort::Sort),
    Boot(BootState),
}

#[derive(Clone, PartialEq)]
enum Background {
    Matrix(Vec<Pixel<Rgb888>>),
}

fn alive(px: Pixel<Rgb888>) -> bool {
    px.0.x >= 0 && px.0.x < DISPLAY_WIDTH
    && px.0.y >= 0 && px.0.y < DISPLAY_HEIGHT
    && px.1 != BLACK
}

fn fade(color: Rgb888, steps: u8) -> Rgb888 {
    Rgb888::new(color.r() >> steps, color.g() >> steps, color.b() >> steps)
}

fn render_matrix(data: &mut Vec<Pixel<Rgb888>>, driver: &mut LedMatrix) -> Result<Option<u64>, Ws2812Esp32RmtDriverError> {
    for point in data.iter_mut() {
        let mut px = point.clone();
        while alive(px) {
            px.draw(driver)?;
            px.0.y -= 1;
            px.1 = fade(px.1, 1);
        }

        if alive(*point) {
            if random::<u8>() % 4 == 0 {
                point.0.y += 1;
            }
        } else {
            if random::<u8>() % 32 == 0 {
                point.0.x = (random::<u8>() % (DISPLAY_WIDTH as u8)) as i32;
                point.0.y = 0;
                point.1 = Rgb888::new(random::<u8>() % 64, random::<u8>(), random::<u8>() % 128);
            }
        }
    }
    Ok(Some(50))
}

impl Background {
    pub fn new_matrix() -> Self {
        Background::Matrix(vec![Pixel(Point::zero(), BLACK); 48])
    }
    pub fn render(&mut self, driver: &mut LedMatrix) -> Result<Option<u64>, Ws2812Esp32RmtDriverError> {
        match self {
            Background::Matrix(ref mut data) => render_matrix(data, driver),
        }
    }
}

#[derive(Clone, PartialEq)]
enum CurrentDisplay {
    Expression(Expression),
    Animation(InternalAnimation, u8),
    Text(MonoTextStyle<'static, BinaryColor>, String),
    TextTwoLines(MonoTextStyle<'static, BinaryColor>, String, String),
}

pub struct Display<'d> {
    ws2812_driver: LedMatrix<'d>,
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
            background: Background::new_matrix(),
        })
    }

    pub fn set_brightness(&mut self, brightness: u8) {
        self.ws2812_driver.set_brightness(brightness);
    }

    pub fn expression(&mut self, expression: Expression) {
        self.current_display = CurrentDisplay::Expression(expression);
    }

    pub fn color(&mut self, color: ColorizerSelection) {
        self.colorizer = color;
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
            Animation::Bubblesort => InternalAnimation::Sort(self::sort::Sort::new_bubble()),
            Animation::Quicksort => InternalAnimation::Sort(self::sort::Sort::new_quick()),
            Animation::Boot => InternalAnimation::Boot(BootState::Sort(self::sort::Sort::new_bubble())),
        };
        self.current_display = CurrentDisplay::Animation(anim, 0);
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

    pub fn scroll_text<S: Into<String>>(&mut self, line: S, speed: u8) -> CurrentDisplay {
        let line = line.into();
        let width = measure_text_width(&SMALL_TEXT, &line)
            + SMALL_TEXT.font.character_size.width * 3;
        CurrentDisplay::Animation(
            InternalAnimation::ScrollText {
                line,
                width: width as _,
                speed: speed,
            },
            0,
        )
    }

    pub fn render(&mut self) -> Result<Option<u64>, Ws2812Esp32RmtDriverError> {
        self.ws2812_driver.clear_with_black()?;
        let bg_sleep = self.background.render(&mut self.ws2812_driver)?;
        let fg_sleep = match &mut self.current_display {
            CurrentDisplay::Expression(expr) => {
                display_expr(&mut self.ws2812_driver, *expr, self.colorizer)?;
                None
            }
            CurrentDisplay::Animation(anim, state) => {
                let (next_state, sleep) = display_anim(&mut self.ws2812_driver, anim, state, self.colorizer)?;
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
    state: &mut u8,
    color: C,
) -> Result<(Option<CurrentDisplay>, Option<u64>), Ws2812Esp32RmtDriverError> {
    match (anim, *state) {
        (InternalAnimation::Wink, 0) => {
            display_expr(driver, Expression::Wink, color)?;
            *state = 1;
            Ok((None, Some(180)))
        }
        (InternalAnimation::Wink, 1) => {
            display_expr(driver, Expression::EyesOpen, color)?;
            Ok((Some(CurrentDisplay::Expression(Expression::EyesOpen)), None))
        }
        (InternalAnimation::Wink, _) => unreachable!(),
        (
            InternalAnimation::ScrollText {
                line,
                width,
                speed,
            },
            offset,
        ) => {
            let text = Text::new(&line, Point::new(0, 10), SMALL_TEXT);
            let mut target = driver.translated(Point::new(offset as i32, 0));
            colorized(color.clone(), &text).draw(&mut target)?;
            let mut target = driver.translated(Point::new((offset as i32) - (*width as i32), 0));
            colorized(color, &text).draw(&mut target)?;

            if offset == 0 {
                *state = *width;
            }
            *state -= 1;

            Ok((None, Some(*speed as _)))
        }
        (
            InternalAnimation::ScrollTwoLines {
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
            colorized(color.clone(), &text1).draw(&mut target)?;
            colorized(color.clone(), &text2).draw(&mut target)?;
            let mut target = driver.translated(Point::new((offset as i32) - (*width as i32), 0));
            colorized(color.clone(), &text1).draw(&mut target)?;
            colorized(color.clone(), &text2).draw(&mut target)?;

            if offset == 0 {
                *state = *width;
            }
            *state -= 1;

            Ok((None, Some(*speed as _)))
        }
        (InternalAnimation::Sort(state), _) => {
            let result = state.next();
            display_sort_state(driver, state, color)?;
            if result {
                state.reshuffle();
                Ok((None, Some(500)))
            } else {
                Ok((None, Some(100)))
            }
        }
        (InternalAnimation::Boot(BootState::Sort(state)), _) => {
            let result = state.next();
            display_sort_state(driver, state, color)?;
            if result {
                Ok((Some(CurrentDisplay::Animation(InternalAnimation::Boot(BootState::TransformTriangle), 0)), Some(100)))
            } else {
                Ok((None, Some(100)))
            }
        }
        (InternalAnimation::Boot(BootState::TransformTriangle), _) => {
            let top = Point::new(15, 0 + ((*state << 3) as i32 * 3) / 256);
            let left = Point::new(0 + ((*state << 3) as i32 * 11) / 256, 15 - ((*state << 3) as i32 * 4) / 256);
            let right = Point::new(31 - ((*state << 3) as i32 * 11) / 256, 15 - ((*state << 3) as i32 * 4) / 256);
            colorized(color,
                &Triangle::new(top, left, right)
                    .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)))
                .draw(driver)?;
            if *state >= 31 {
                Ok((Some(CurrentDisplay::Animation(InternalAnimation::Boot(BootState::FadeInCarbo), 0)), Some(100)))
            } else {
                *state += 1;
                Ok((None, Some(100)))
            }
        }
        (InternalAnimation::Boot(BootState::FadeInCarbo), _) => {
            let top = Point::new(15, 3);
            let left = Point::new(11, 11);
            let right = Point::new(19, 11);
            colorized_image(fade_in(color.clone(), *state << 3), &crate::image::CARBO, Point::new(8, 1)).draw(driver)?;
            colorized(color,
                &Triangle::new(top, left, right)
                    .into_styled(PrimitiveStyle::with_stroke(BinaryColor::On, 1)))
                .draw(driver)?;
            if *state >= 31 {
                Ok((Some(CurrentDisplay::Expression(Expression::Carbo)), Some(100)))
            } else {
                *state += 1;
                Ok((None, Some(100)))
            }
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
