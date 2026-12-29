//! Versions: separate lines of edits of one photo. The list shows the latest state of each.
use crate::{
    app::*,
    dialogs::{Dialog, NameFor, Which},
    marks::COLOURS,
    panels::head_button,
    projects::line,
    theme::{Icon, ROUND, icon, pal},
    widgets::*,
};
use eframe::egui::*;

/// The colour of a version in the tree and in the list.
pub fn colour(i: usize) -> Color32 {
    const ORDER: [usize; 7] = [2, 6, 4, 7, 3, 5, 1];
    COLOURS[ORDER[i % ORDER.len()]]
}
enum Act {
    Go(usize),
    Rename(usize),
    Compare(usize),
    Export(usize),
    Remove(usize),
}
impl App {
    pub fn versions_tray(&mut self, ui: &mut Ui) {
        let mut open = !self.ui.closed.contains("Versions");
        let mut new = false;
        tray(
            ui,
            "Versions",
            &mut open,
            false,
            |ui, r| {
                let tip = "Start another version from here. This one stays as it is.";
                new = head_button(ui, r, 12.0, "New", tip);
            },
            |ui| self.version_list(ui),
        );
        self.set_open("Versions", open);
        if new {
            self.versions(|h| {
                h.add_version();
            });
            let name = self
                .cur
                .map(|c| self.history(c))
                .map(|h| h.versions()[h.version()].name.clone());
            self.say(format!(
                "Started {}. Your edits now go there.",
                name.unwrap_or_default()
            ));
        }
    }
    fn version_list(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let Some(id) = self.cur else { return };
        let h = self.history(id).clone();
        let mut act = None;
        for (i, v) in h.versions().iter().enumerate() {
            let on = i == h.version();
            let size = vec2(ui.available_width(), 50.0);
            let (r, s) = ui.allocate_exact_size(size, Sense::click());
            s.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &v.name));
            let fill = if on {
                ui.visuals().widgets.active.weak_bg_fill
            } else {
                ui.style().interact(&s).weak_bg_fill
            };
            ui.painter().rect_filled(r, ROUND, fill);
            let c = Rect::from_min_size(r.min + vec2(7.0, 6.0), vec2(50.0, 38.0));
            if ui.is_rect_visible(r) {
                match self.version_thumb(id, v.tip()) {
                    Some((t, s)) => {
                        let k = (c.width() / s.x).max(c.height() / s.y);
                        let uv = Rect::from_center_size(pos2(0.5, 0.5), c.size() / (s * k));
                        let pic = epaint::RectShape::filled(c, 6.0, Color32::WHITE);
                        ui.painter().add(pic.with_texture(t, uv));
                    }
                    None => {
                        ui.painter().rect_filled(c, 6.0, p.track);
                    }
                }
            }
            let y = r.center().y;
            let x = c.right() + 11.0;
            ui.painter()
                .circle_filled(pos2(x + 3.5, y - 8.5), 3.8, colour(i));
            let more = Rect::from_center_size(pos2(r.right() - 17.0, y), vec2(26.0, 28.0));
            let room = more.left() - x;
            let f = FontId::proportional;
            line(
                ui,
                pos2(x + 13.0, y - 8.5),
                &v.name,
                f(12.5),
                p.ink,
                room - 13.0,
            );
            let last = &h.commits()[v.tip()].label;
            line(ui, pos2(x, y + 8.5), last, f(11.5), p.dim, room);
            let m = ui.interact(more, ui.scope_id().with(("version", i)), Sense::click());
            m.widget_info(|| {
                WidgetInfo::labeled(Role::Button, true, format!("Options for {}", v.name))
            });
            if ui.rect_contains_pointer(r) || Popup::menu(&m).is_open() {
                if m.hovered() {
                    ui.painter().rect_filled(more, 6.0, p.raise);
                }
                let q = Rect::from_center_size(more.center(), Vec2::splat(15.0));
                icon(ui.painter(), q, Icon::More, p.ink);
            }
            let one = h.versions().len() == 1;
            Popup::menu(&m).show(|ui| menu(ui, i, on, one, &mut act));
            s.context_menu(|ui| menu(ui, i, on, one, &mut act));
            if s.clicked() {
                act = Some(Act::Go(i));
            }
        }
        match act {
            None => {}
            Some(Act::Go(i)) => self.versions(|h| h.switch(i)),
            Some(Act::Rename(i)) => {
                let text = h.versions()[i].name.clone();
                self.dialog = Some(Dialog::Name {
                    what: NameFor::Version(i),
                    text,
                });
            }
            Some(Act::Compare(i)) => {
                self.ui.before = h.versions()[i].tip();
                self.ui.reference = None;
                if self.ui.compare == Compare::One {
                    self.compare(Compare::Side);
                }
            }
            Some(Act::Export(i)) => {
                self.sel = [id].into();
                Dialog::export(self);
                if let Some(Dialog::Export { which, .. }) = &mut self.dialog {
                    *which = Which::Only(i);
                }
            }
            Some(Act::Remove(i)) => {
                self.versions(|h| {
                    h.remove_version(i);
                });
                self.say("Removed the version. Its steps are still in History.");
            }
        }
    }
}
fn menu(ui: &mut Ui, i: usize, on: bool, one: bool, act: &mut Option<Act>) {
    ui.set_min_width(180.0);
    let mut hit = |ui: &mut Ui, can: bool, t: &str, a: Act| {
        if ui.add_enabled(can, Button::new(t)).clicked() {
            *act = Some(a);
            ui.close();
        }
    };
    hit(ui, true, "Rename", Act::Rename(i));
    hit(ui, !on, "Compare with the current one", Act::Compare(i));
    hit(ui, true, "Export this version", Act::Export(i));
    hit(ui, !one, "Remove", Act::Remove(i));
}
