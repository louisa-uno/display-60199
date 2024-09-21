use embedded_graphics::{
    image::Image, mono_font::MonoTextStyle, pixelcolor::Rgb888, prelude::*, text::Text,
};

#[allow(dead_code)]
mod image {
    include!(concat!(env!("OUT_DIR"), "/images.rs"));
}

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

fn main() {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    log::info!("beep~");

    let peripherals = esp_idf_hal::peripherals::Peripherals::take().unwrap();
    let led_pin = peripherals.pins.gpio0;
    let rmt = peripherals.rmt.channel0;
    let mut ws2812 = LedMatrix::new(rmt, led_pin).unwrap();
    ws2812.set_brightness(8);

    log::info!("acquired ws2812 driver");

    //display_error(&mut ws2812).unwrap();
    //scroll_text(&mut ws2812).unwrap();
    display_expr(&mut ws2812, Expression::EyesOpen).unwrap();

    loop {
        std::thread::sleep(std::time::Duration::from_millis(5000));
        animate_wink(&mut ws2812).unwrap();
    }

    log::info!("done");
}

fn scroll_text(
    ws2812: &mut LedMatrix,
) -> Result<(), ws2812_esp32_rmt_driver::Ws2812Esp32RmtDriverError> {
    let text_style = MonoTextStyle::new(
        &embedded_graphics::mono_font::ascii::FONT_5X7,
        Rgb888::new(0x44, 0x07, 0x29),
    );
    let text1 = Text::new("beep~", Point::new(0, 6), text_style);
    let text2 = Text::new("440729", Point::new(0, 14), text_style);

    let mut offset = 0;

    loop {
        ws2812.clear_with_black()?;

        let mut target = ws2812.translated(Point::new(offset, 0));
        text1.draw(&mut target)?;
        text2.draw(&mut target)?;
        let mut target = ws2812.translated(Point::new(40 + offset, 0));
        text1.draw(&mut target)?;
        text2.draw(&mut target)?;

        ws2812.flush()?;

        offset -= 1;
        if offset == -40 {
            offset = 0;
        }

        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

fn display_error(
    ws2812: &mut LedMatrix,
) -> Result<(), ws2812_esp32_rmt_driver::Ws2812Esp32RmtDriverError> {
    ws2812.clear_with_black()?;
    let text_style =
        MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_6X13, Rgb888::RED);
    Text::new("ERROR", Point::new(2, 11), text_style).draw(ws2812)?;
    ws2812.flush()?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Expression {
    Blush,
    AngleEyes,
    EyesOpen,
    Wink,
    Eepy,
    W,
}

fn animate_wink(
    ws2812: &mut LedMatrix,
) -> Result<(), ws2812_esp32_rmt_driver::Ws2812Esp32RmtDriverError> {
    display_expr(ws2812, Expression::Wink)?;
    std::thread::sleep(std::time::Duration::from_millis(180));
    display_expr(ws2812, Expression::EyesOpen)
}

fn display_expr(
    ws2812: &mut LedMatrix,
    expression: Expression,
) -> Result<(), ws2812_esp32_rmt_driver::Ws2812Esp32RmtDriverError> {
    ws2812.clear_with_black()?;
    match expression {
        Expression::AngleEyes | Expression::Blush => {
            Image::new(&crate::image::EYE_LEFT_ANGLE, Point::new(6, 3)).draw(ws2812)?;
            Image::new(&crate::image::EYE_RIGHT_ANGLE, Point::new(21, 3)).draw(ws2812)?;
        }
        Expression::EyesOpen => {
            Image::new(&crate::image::EYE_OPEN, Point::new(5, 3)).draw(ws2812)?;
            Image::new(&crate::image::EYE_OPEN, Point::new(20, 3)).draw(ws2812)?;
        }
        Expression::Wink => {
            Image::new(&crate::image::EYE_OPEN, Point::new(5, 3)).draw(ws2812)?;
            Image::new(&crate::image::EYE_RIGHT_ANGLE, Point::new(21, 3)).draw(ws2812)?;
        }
        Expression::Eepy => {
            Image::new(&crate::image::EYE_CLOSED, Point::new(5, 10)).draw(ws2812)?;
            Image::new(&crate::image::EYE_CLOSED, Point::new(20, 10)).draw(ws2812)?;
        }
        Expression::W => {
            Image::new(&crate::image::EYE_W, Point::new(5, 6)).draw(ws2812)?;
            Image::new(&crate::image::EYE_W, Point::new(20, 6)).draw(ws2812)?;
        }
    }
    if expression == Expression::Blush {
        Image::new(&crate::image::BLUSH, Point::new(11, 3)).draw(ws2812)?;
    }
    ws2812.flush()?;

    Ok(())
}
