//! The experimental rasterizer borrows the shell's native RGB565 buffer.

use crate::color::{to_rgb8, Color};
use crate::geom::Rect;
use mirui::render::backends::sw::SwRenderer;
use mirui::render::painter::Painter;
use mirui::render::texture::{ColorFormat, Texture};
use mirui::types::{Color as Ink, Fixed, Rect as Quad};

fn quad(rect: Rect) -> Quad {
    Quad {
        x: Fixed::from_int(rect.x),
        y: Fixed::from_int(rect.y),
        w: Fixed::from_int(rect.w),
        h: Fixed::from_int(rect.h),
    }
}

pub(crate) fn fill_rect(
    pixels: &mut [Color],
    width: i32,
    height: i32,
    rect: Rect,
    clip: Rect,
    radius: i32,
    color: Color,
) -> bool {
    if rect.intersect(&clip).is_empty() {
        return true;
    }
    let (Ok(width), Ok(height)) = (u16::try_from(width), u16::try_from(height)) else {
        return false;
    };
    let Ok(texture) = Texture::new(
        bytemuck::cast_slice_mut(pixels),
        width,
        height,
        ColorFormat::RGB565,
    ) else {
        return false;
    };
    let [r, g, b] = to_rgb8(color);
    let mut renderer = SwRenderer::new(texture);
    Painter::new(&mut renderer).fill_rect(
        &quad(rect),
        &quad(clip),
        &Ink::rgb(r, g, b),
        Fixed::from_int(radius),
        255,
    );
    true
}

#[cfg(test)]
mod tests {
    use crate::{Canvas, Rect};

    #[test]
    fn opaque_rgb565_and_clipped_edges_match_existing_fills() {
        let mut old = Canvas::new(11, 7);
        let mut mirui = old.clone();
        mirui.set_mirui(true);
        for canvas in [&mut old, &mut mirui] {
            canvas.fill(canvas.bounds(), 0x83da);
            canvas.set_clip(Rect::new(1, 1, 9, 5));
            canvas.fill(Rect::new(-2, 2, 13, 4), 0x07e0);
            canvas.fill(Rect::new(2, -1, 5, 4), 0xf800);
            canvas.fill(Rect::new(11, 4, 1, 1), 0xffff);
        }
        for y in 0..old.height() {
            assert_eq!(mirui.row(y), old.row(y));
        }
    }

    #[test]
    fn a_clipped_rounded_fill_keeps_its_original_geometry() {
        let rect = Rect::new(1, 1, 8, 6);
        let clip = Rect::new(4, 0, 7, 8);
        let mut full = Canvas::new(11, 8);
        full.set_mirui(true);
        let mut clipped = full.clone();
        clipped.set_clip(clip);
        full.round_rect(rect, 2, 0xffff);
        clipped.round_rect(rect, 2, 0xffff);
        assert_eq!(full.get(4, 3), 0xffff);
        assert_eq!(full.get(0, 0), 0);
        for y in 0..8 {
            for x in 0..11 {
                let expected = if clip.contains(x, y) {
                    full.get(x, y)
                } else {
                    0
                };
                assert_eq!(clipped.get(x, y), expected);
            }
        }
    }
}
