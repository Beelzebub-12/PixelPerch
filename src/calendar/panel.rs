//! The Calendar tab: the picked day and the time at the left, its month at
//! the right.

use super::dates::{Day, Month, distance, week_start};
use crate::config::Rgba;
use crate::events::AppEvent;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::taskbar::clock::clock_text;
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Align, Painter, TextStyle};

/// The day's column, and the space between it and the month (DIP).
const DAY_W: f32 = 148.0;
const GAP: f32 = 22.0;
const HEAD_H: f32 = 26.0;
const NAMES_H: f32 = 18.0;
const BUTTON: f32 = 26.0;
/// The round mark on today and on the picked day.
const MARK: f32 = 24.0;
const WHEEL_NOTCH: i32 = 120;
/// How often the time is looked at.
const TICK_MS: u32 = 1000;

const GLYPH_BACK: char = '\u{E76B}';
const GLYPH_ON: char = '\u{E76C}';

#[derive(Clone, Debug, PartialEq)]
pub enum CalAction {
    /// Months forward (or back).
    Move(i32),
    Pick(Day),
    Today,
}

pub struct CalendarPanel {
    month: Month,
    picked: Day,
    week_starts: u8,
    /// Wheel movement not yet worth a month.
    wheel: i32,
}

impl CalendarPanel {
    pub fn new() -> Self {
        let today = Day::today();
        CalendarPanel { month: Month::of(today), picked: today, week_starts: 0, wheel: 0 }
    }

    fn go_to(&mut self, d: Day) {
        self.picked = d;
        self.month = Month::of(d);
    }

    fn draw_day(&self, p: &mut Painter, r: RectF, today: Day) {
        let theme = p.theme.clone();
        let d = self.picked;
        let line = |size: f32, weight: u16, color: Rgba| TextStyle { size, weight, color, ..TextStyle::default() };
        p.text(&d.text("dddd"), RectF { y: r.y + 4.0, h: 22.0, ..r }, &line(15.0, 600, theme.accent));
        p.text(&d.day.to_string(), RectF { y: r.y + 24.0, h: 78.0, ..r }, &line(64.0, 600, theme.text));
        p.text(&d.text("MMMM yyyy"), RectF { y: r.y + 106.0, h: 20.0, ..r }, &line(14.0, 600, theme.text));
        let about = format!("{}  ·  Week {}", distance(d, today), d.week());
        p.text(&about, RectF { y: r.y + 127.0, h: 18.0, ..r }, &line(12.0, 400, theme.subtext));
        p.text(&clock_text().0, RectF { y: r.y + 156.0, h: 34.0, ..r }, &line(26.0, 600, theme.text));
    }

    fn draw_head(&self, p: &mut Painter, r: RectF, today: Day, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let title = TextStyle { size: 14.0, weight: 600, color: theme.text, ..TextStyle::default() };
        p.text(&self.month.first().text("MMMM yyyy"), RectF { x: r.x + 12.0, w: r.w - 150.0, ..r }, &title);
        let on = RectF { x: r.x + r.w - BUTTON, w: BUTTON, ..r };
        let back = RectF { x: on.x - BUTTON, ..on };
        for (cell, glyph, by) in [(back, GLYPH_BACK, -1), (on, GLYPH_ON, 1)] {
            p.icon(glyph, cell, 11.0, theme.text);
            hits.push(HitRegion { rect: cell, action: Action::Cal(CalAction::Move(by)), drag: false });
        }
        if self.month != Month::of(today) || self.picked != today {
            let b = RectF { x: back.x - 58.0, y: r.y + 2.0, w: 54.0, h: r.h - 4.0 };
            p.round_rect(b, b.h / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x1F));
            p.text("Today", b, &TextStyle { size: 11.5, weight: 600, color: theme.text, align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: b, action: Action::Cal(CalAction::Today), drag: false });
        }
    }

    fn draw_month(&self, p: &mut Painter, r: RectF, today: Day, hits: &mut Vec<HitRegion>) {
        let theme = p.theme.clone();
        let days = self.month.grid(self.week_starts);
        let (cw, ch) = (r.w / 7.0, (r.h - NAMES_H) / 6.0);
        let name = TextStyle { size: 10.5, weight: 600, color: theme.subtext, align: Align::Center, ..TextStyle::default() };
        for (i, d) in days[..7].iter().enumerate() {
            p.text(&d.text("ddd"), RectF { x: r.x + i as f32 * cw, y: r.y, w: cw, h: NAMES_H }, &name);
        }
        for (i, d) in days.iter().enumerate() {
            let cell = RectF { x: r.x + (i % 7) as f32 * cw, y: r.y + NAMES_H + (i / 7) as f32 * ch, w: cw, h: ch };
            let mark = RectF { x: cell.x + (cw - MARK) / 2.0, y: cell.y + (ch - MARK) / 2.0, w: MARK, h: MARK };
            let ours = Month::of(*d) == self.month;
            let color = if *d == today {
                p.round_rect(mark, MARK / 2.0, theme.accent);
                on_accent(theme.accent)
            } else {
                if *d == self.picked {
                    p.round_rect(mark, MARK / 2.0, Rgba(theme.text.0, theme.text.1, theme.text.2, 0x2E));
                }
                let dim = Rgba(theme.subtext.0, theme.subtext.1, theme.subtext.2, theme.subtext.3 / 2);
                if ours { theme.text } else { dim }
            };
            let weight = if *d == today || *d == self.picked { 700 } else { 400 };
            p.text(&d.day.to_string(), cell, &TextStyle { size: 12.0, weight, color, align: Align::Center, ..TextStyle::default() });
            hits.push(HitRegion { rect: cell, action: Action::Cal(CalAction::Pick(*d)), drag: false });
        }
    }
}

/// Black or white, whichever reads better on the accent.
fn on_accent(c: Rgba) -> Rgba {
    let light = 0.299 * f32::from(c.0) + 0.587 * f32::from(c.1) + 0.114 * f32::from(c.2);
    if light > 140.0 { Rgba(0x10, 0x10, 0x12, 0xFF) } else { Rgba(0xFF, 0xFF, 0xFF, 0xFF) }
}

impl Panel for CalendarPanel {
    fn id(&self) -> PanelId {
        PanelId::Calendar
    }

    fn on_open(&mut self, _ctx: &mut Ctx) {
        self.week_starts = week_start();
        self.wheel = 0;
        self.go_to(Day::today());
    }

    fn on_close(&mut self, _ctx: &mut Ctx) {}

    fn draw(&mut self, p: &mut Painter, area: RectF, hits: &mut Vec<HitRegion>) {
        let today = Day::today();
        self.draw_day(p, RectF { w: DAY_W, ..area }, today);
        let right = RectF { x: area.x + DAY_W + GAP, w: area.w - DAY_W - GAP, ..area };
        self.draw_head(p, RectF { h: HEAD_H, ..right }, today, hits);
        self.draw_month(p, RectF { y: right.y + HEAD_H + 2.0, h: right.h - HEAD_H - 2.0, ..right }, today, hits);
    }

    fn on_action(&mut self, a: &Action, _ctx: &mut Ctx) -> bool {
        let Action::Cal(a) = a else { return false };
        match a {
            CalAction::Move(by) => self.month = self.month.moved(*by),
            CalAction::Pick(d) => self.go_to(*d),
            CalAction::Today => self.go_to(Day::today()),
        }
        true
    }

    fn on_event(&mut self, _e: &AppEvent, _ctx: &mut Ctx) -> bool {
        false
    }

    fn tick_ms(&self) -> Option<u32> {
        Some(TICK_MS)
    }

    /// One notch, one month; touchpads send notches in small pieces.
    fn on_wheel(&mut self, delta: i32) -> bool {
        self.wheel += delta;
        let notches = self.wheel / WHEEL_NOTCH;
        self.wheel -= notches * WHEEL_NOTCH;
        self.month = self.month.moved(-notches);
        notches != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_moves_whole_months_and_collects_small_steps() {
        let mut c = CalendarPanel::new();
        c.month = Month { year: 2026, month: 12 };
        assert!(c.on_wheel(-120));
        assert_eq!(c.month, Month { year: 2027, month: 1 });
        assert!(!c.on_wheel(60));
        assert!(c.on_wheel(60));
        assert_eq!(c.month, Month { year: 2026, month: 12 });
    }

    #[test]
    fn picking_a_neighbouring_months_day_goes_there() {
        let mut c = CalendarPanel::new();
        c.go_to(Day { year: 2027, month: 1, day: 2 });
        assert_eq!((c.month, c.picked.day), (Month { year: 2027, month: 1 }, 2));
    }

    #[test]
    fn numbers_stay_readable_on_any_accent() {
        assert_eq!(on_accent(Rgba(0x2B, 0xE4, 0xEA, 0xFF)).0, 0x10);
        assert_eq!(on_accent(Rgba(0x10, 0x20, 0x90, 0xFF)).0, 0xFF);
    }

    #[test]
    #[ignore = "a picture for the README"]
    fn picture_calendar() {
        crate::ui::painter::shot::tab(PanelId::Calendar, |p, area, hits| CalendarPanel::new().draw(p, area, hits));
    }
}
