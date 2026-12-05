use gh0st_app::gfx::{widgets, Rect};
use gh0st_app::{Key, Ui};
use gh0st_core::i18n::tr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Column {
    Hour,
    Minute,
}

pub struct Wheel {
    hour: i32,
    minute: i32,
    column: Column,
    pub adding: bool,
}

impl Wheel {
    pub fn new(minutes: u16, adding: bool) -> Self {
        Self {
            hour: i32::from(minutes / 60),
            minute: i32::from(minutes % 60),
            column: Column::Hour,
            adding,
        }
    }

    pub fn minutes(&self) -> u16 {
        (self.hour * 60 + self.minute) as u16
    }

    pub fn key(&mut self, key: Key) {
        match key {
            Key::Left => self.column = Column::Hour,
            Key::Right => self.column = Column::Minute,
            Key::Tab => {
                self.column = match self.column {
                    Column::Hour => Column::Minute,
                    Column::Minute => Column::Hour,
                };
            }
            Key::Up | Key::Down => {
                let step = if key == Key::Up { -1 } else { 1 };
                match self.column {
                    Column::Hour => self.hour = rotate(self.hour, step, 24),
                    Column::Minute => self.minute = rotate(self.minute, step, 60),
                }
            }
            _ => {}
        }
    }

    pub fn draw(&self, ui: &mut Ui) {
        let area = ui.area();
        let t = *ui.theme();
        let c = ui.canvas();
        let cx = area.x + area.w / 2;
        let top = area.y + 5;
        let column_w = 73;
        let columns = [
            (Column::Hour, cx - column_w - 10, self.hour, 24, tr("Hour")),
            (Column::Minute, cx + 10, self.minute, 60, tr("Minute")),
        ];
        for (column, x, n, size, label) in columns {
            let selected = self.column == column;
            let mid = Rect::new(x, top + 37, column_w, 35);
            if selected {
                widgets::selection(c, &t, mid);
            } else {
                c.stroke_round_rect(mid, t.m.radius, t.c.border);
            }
            widgets::text_centre(
                c,
                t.f.small_bold,
                Rect::new(x, top, column_w, 18),
                label,
                if selected { t.c.accent } else { t.c.muted },
            );
            widgets::text_centre(
                c,
                t.f.body,
                Rect::new(x, top + 19, column_w, 17),
                &format!("{:02}", rotate(n, -1, size)),
                t.c.muted,
            );
            widgets::text_centre(c, t.f.big, mid, &format!("{n:02}"), t.c.fg);
            widgets::text_centre(
                c,
                t.f.body,
                Rect::new(x, top + 73, column_w, 17),
                &format!("{:02}", rotate(n, 1, size)),
                t.c.muted,
            );
        }
        widgets::text_centre(
            c,
            t.f.title,
            Rect::new(cx - 10, top + 37, 20, 35),
            ":",
            t.c.muted,
        );
        widgets::text_centre(
            c,
            t.f.small,
            Rect::new(area.x, area.bottom() - 19, area.w, 17),
            tr("F/X adjust · Tab switches column"),
            t.c.muted,
        );
    }
}

fn rotate(n: i32, step: i32, size: i32) -> i32 {
    (n + step).rem_euclid(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheels_wrap_independently_each_way() {
        let mut wheel = Wheel::new(0, false);
        wheel.key(Key::Up);
        assert_eq!(wheel.minutes(), 23 * 60);
        wheel.key(Key::Tab);
        wheel.key(Key::Up);
        assert_eq!(wheel.minutes(), 23 * 60 + 59);
        wheel.key(Key::Down);
        assert_eq!(wheel.minutes(), 23 * 60);
        wheel.key(Key::Left);
        wheel.key(Key::Down);
        assert_eq!(wheel.minutes(), 0);
    }
}
