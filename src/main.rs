use embedded_graphics::{mono_font::MonoTextStyle, pixelcolor::Rgb888, prelude::*, text::Text};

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
    let mut ws2812 = ws2812_esp32_rmt_driver::lib_embedded_graphics::Ws2812DrawTarget::<
        ThatFuckingDisplayShape,
    >::new(rmt, led_pin)
    .unwrap();
    ws2812.set_brightness(8);

    log::info!("acquired ws2812 driver");

    let text_style = MonoTextStyle::new(
        &embedded_graphics::mono_font::ascii::FONT_5X7,
        Rgb888::new(0x44, 0x07, 0x29),
    );
    let text1 = Text::new("beep~", Point::new(0, 6), text_style);
    let text2 = Text::new("440729", Point::new(0, 14), text_style);

    let mut offset = 0;

    loop {
        ws2812.clear_with_black().unwrap();

        let mut target = ws2812.translated(Point::new(offset, 0));
        text1.draw(&mut target).unwrap();
        text2.draw(&mut target).unwrap();
        let mut target = ws2812.translated(Point::new(40 + offset, 0));
        text1.draw(&mut target).unwrap();
        text2.draw(&mut target).unwrap();

        ws2812.flush().unwrap();

        offset -= 1;
        if offset == -40 {
            offset = 0;
        }

        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
