use embedded_graphics::{
    mono_font::MonoTextStyle, pixelcolor::Rgb888, prelude::*, primitives::Rectangle, text::Text,
};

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

    let text = MonoTextStyle::new(&embedded_graphics::mono_font::ascii::FONT_5X7, Rgb888::RED);

    let mut offset = 0;

    loop {
        ws2812.clear_with_black().unwrap();
        Text::new("beep~", Point::new(0 + offset, 6), text)
            .draw(&mut ws2812)
            .unwrap();
        Text::new("440729", Point::new(0 + offset, 14), text)
            .draw(&mut ws2812)
            .unwrap();
        ws2812.flush().unwrap();

        offset -= 1;
        if offset < -32 {
            offset = 32;
        }

        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
