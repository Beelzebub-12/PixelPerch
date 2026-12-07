//! Placeholder panel that draws its title; replaced by each panel's own task.

use crate::events::AppEvent;
use crate::layout::RectF;
use crate::panels::{Ctx, Panel, PanelId};
use crate::ui::hit::{Action, HitRegion};
use crate::ui::painter::{Painter, TextStyle};

pub struct StubPanel(pub PanelId);

impl Panel for StubPanel {
    fn id(&self) -> PanelId {
        self.0
    }
    fn on_open(&mut self, _: &mut Ctx) {}
    fn on_close(&mut self, _: &mut Ctx) {}
    fn draw(&mut self, p: &mut Painter, area: RectF, _: &mut Vec<HitRegion>) {
        let st = TextStyle { size: 15.0, weight: 600, color: p.theme.subtext, ..TextStyle::default() };
        p.text(self.0.title(), area, &st);
    }
    fn on_action(&mut self, _: &Action, _: &mut Ctx) -> bool {
        false
    }
    fn on_event(&mut self, _: &AppEvent, _: &mut Ctx) -> bool {
        false
    }
}
