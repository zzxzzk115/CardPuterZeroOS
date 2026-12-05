//! The splash progress row uses retained mirui widgets and its flex layout.

use gh0st_ui::color::{to_rgb8, Color};
use gh0st_ui::{Canvas, Rect};
use mirui::app::App;
use mirui::ecs::Entity;
use mirui::render::texture::ColorFormat;
use mirui::surface::framebuf::FramebufSurface;
use mirui::surface::FramebufferAccess;
use mirui::types::{Color as Ink, Dimension, Fixed, PhysicalRect};
use mirui::ui::layout::LayoutStyle;
use mirui::ui::Style;

pub(crate) struct Track<const N: usize> {
    app: App<FramebufSurface<fn(&[u8], PhysicalRect)>>,
    segments: [Entity; N],
}

impl<const N: usize> Track<N> {
    pub(crate) fn new(rect: Rect, width: i32, gap: i32, background: Color) -> Self {
        let surface = FramebufSurface::with_format(
            rect.w as u16,
            rect.h as u16,
            ColorFormat::RGB565,
            (|_, _| {}) as fn(&[u8], PhysicalRect),
        );
        let mut app = App::new(surface);
        app.with_widget(mirui::ui::style_view::view());
        let root = app
            .spawn_root()
            .bg_color(ink(background))
            .layout(
                LayoutStyle {
                    width: Dimension::FULL,
                    height: Dimension::FULL,
                    ..Default::default()
                }
                .with_gap(Dimension::px(gap)),
            )
            .id();
        let segments = app.compose(root, |children| {
            std::array::from_fn(|_| {
                children.spawn(Style {
                    layout: LayoutStyle {
                        width: Dimension::px(width),
                        height: Dimension::FULL,
                        ..Default::default()
                    },
                    border_radius: Fixed::ONE,
                    ..Default::default()
                })
            })
        });
        Self { app, segments }
    }

    pub(crate) fn paint(&mut self, canvas: &mut Canvas, rect: Rect, colors: [Color; N]) -> bool {
        for (entity, color) in self.segments.into_iter().zip(colors) {
            let Some(style) = self.app.world.get_mut::<Style>(entity) else {
                return false;
            };
            let color = ink(color).into();
            if style.bg_color != Some(color) {
                style.bg_color = Some(color);
                self.app.world.invalidate_visual(entity);
            }
        }
        if self.app.render_dirty().is_err() {
            return false;
        }
        let texture = self.app.backend.framebuffer();
        let Ok(Some(pixels)) = texture.pixels() else {
            return false;
        };
        let width = rect.w as usize;
        for (y, src) in pixels.bytes().chunks_exact(width * 2).enumerate() {
            let row = canvas.row_mut(rect.y + y as i32);
            for (dst, pixel) in row[rect.x as usize..rect.right() as usize]
                .iter_mut()
                .zip(src.chunks_exact(2))
            {
                *dst = u16::from_le_bytes([pixel[0], pixel[1]]);
            }
        }
        true
    }
}

fn ink(color: Color) -> Ink {
    let [r, g, b] = to_rgb8(color);
    Ink::rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_segments_use_the_gap_and_repaint_changed_colors() {
        let rect = Rect::new(1, 1, 17, 4);
        let mut canvas = Canvas::new(19, 6);
        let mut track = Track::<2>::new(rect, 7, 3, 0x001f);
        assert!(track.paint(&mut canvas, rect, [0xf800, 0x07e0]));
        assert_eq!(canvas.get(4, 2), 0xf800);
        assert_eq!(canvas.get(9, 2), 0x001f);
        assert_eq!(canvas.get(14, 2), 0x07e0);
        assert!(track.paint(&mut canvas, rect, [0x07e0, 0xf800]));
        assert_eq!(canvas.get(4, 2), 0x07e0);
        assert_eq!(canvas.get(9, 2), 0x001f);
        assert_eq!(canvas.get(14, 2), 0xf800);
    }
}
