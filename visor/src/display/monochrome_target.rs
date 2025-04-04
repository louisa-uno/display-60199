use embedded_graphics::{
    draw_target::DrawTarget,
    geometry::Dimensions,
    iterator::ContiguousIteratorExt,
    pixelcolor::{BinaryColor, RgbColor},
    primitives::Rectangle,
    Pixel,
};

pub struct MonochromeDrawTarget<'a, T, C> {
    parent: &'a mut T,
    color: C,
    background: C,
}

impl<'a, T, C> MonochromeDrawTarget<'a, T, C>
where
    T: DrawTarget<Color = C>,
    C: RgbColor,
{
    pub fn new(parent: &'a mut T, color: C, background: C) -> Self {
        Self { parent, color, background }
    }
}

impl<'a, T: DrawTarget, C> Dimensions for MonochromeDrawTarget<'a, T, C> {
    fn bounding_box(&self) -> Rectangle {
        self.parent.bounding_box()
    }
}

impl<'a, T, C> DrawTarget for MonochromeDrawTarget<'a, T, C>
where
    T: DrawTarget<Color = C>,
    C: RgbColor,
{
    type Color = BinaryColor;
    type Error = T::Error;

    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        if color.is_on() {
            self.parent.clear(C::BLACK)
        } else {
            self.parent.clear(self.color)
        }
    }

    fn fill_solid(&mut self, area: &Rectangle, color: Self::Color) -> Result<(), Self::Error> {
        self.fill_contiguous(area, std::iter::repeat(color))
    }

    fn fill_contiguous<I>(&mut self, area: &Rectangle, colors: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Self::Color>,
    {
        self.draw_iter(colors.into_iter().into_pixels(area))
    }

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        self.parent.draw_iter(
            pixels
                .into_iter()
                .filter(|p| p.1.is_on())
                .map(|pixel| Pixel(pixel.0, self.color)),
        )
    }
}
