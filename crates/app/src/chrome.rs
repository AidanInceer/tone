//! The window frame: top bar, window buttons, resize edges and the tabs that open and close panels.
use crate::{
    app::*,
    dialogs::Dialog,
    library::frame,
    system::MAC,
    theme::{Icon, LINE, ROUND, bold, icon, logo, pal},
    widgets::*,
};
use eframe::egui::*;

const HEIGHT: f32 = 46.0;
/// Smallest, normal and largest width of the left and the right panel.
pub const PANELS: [(f32, f32, f32); 2] = [(210.0, 250.0, 440.0), (300.0, 350.0, 560.0)];
/// Buttons that act on the whole window sit in a row of this width.
const BUTTONS: f32 = if MAC { 0.0 } else { 3.0 * 46.0 };
/// Room for the round buttons of a Mac window.
const MAC_BUTTONS: f32 = 74.0;

impl App {
    pub fn top_bar(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        Panel::top("bar")
            .exact_size(HEIGHT)
            .frame(frame(ui, p.base, Margin::ZERO))
            .show(ui, |ui| {
                let r = ui.max_rect();
                let ctx = ui.ctx().clone();
                let max = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                // The empty part of the bar moves the window. Buttons come later, so they win.
                let bar = ui.interact(r, ui.scope_id().with("move"), Sense::click_and_drag());
                if bar.double_clicked() {
                    ctx.send_viewport_cmd(ViewportCommand::Maximized(!max));
                } else if bar.drag_started_by(PointerButton::Primary) {
                    ctx.send_viewport_cmd(ViewportCommand::StartDrag);
                }
                let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
                let start = if MAC && !full { MAC_BUTTONS } else { 12.0 };
                let left = Rect::from_min_max(
                    r.min + vec2(start, 0.0),
                    pos2(r.center().x - 60.0, r.bottom()),
                );
                let left_end = ui
                    .scope_builder(
                        UiBuilder::new()
                            .max_rect(left)
                            .layout(Layout::left_to_right(Align::Center)),
                        |ui| {
                            let (mark, _) =
                                ui.allocate_exact_size(vec2(26.0, 26.0), Sense::hover());
                            logo(ui.painter(), mark, p.ink);
                            ui.add_space(4.0);
                            self.panel_button(ui, true);
                            ui.add_space(4.0);
                            let mut mode = self.mode;
                            if segments_sized(
                                ui,
                                &mut mode,
                                &[(Mode::Library, "Library"), (Mode::Edit, "Edit")],
                                150.0,
                            ) {
                                match mode {
                                    Mode::Library => self.library(),
                                    Mode::Edit => self.start_edit(),
                                }
                            }
                            self.job(ui);
                            if self.update.ready() {
                                ui.add_space(8.0);
                                let tip = "A new version of Tone is ready. Your edits are saved.";
                                if solid_button(ui, "Relaunch to update", true)
                                    .hint(tip)
                                    .clicked()
                                {
                                    self.relaunch();
                                }
                            }
                            ui.min_rect().right()
                        },
                    )
                    .inner;
                let right = Rect::from_min_max(
                    pos2(r.center().x + 60.0, r.top()),
                    pos2(r.right() - BUTTONS - 10.0, r.bottom()),
                );
                let right_end = ui
                    .scope_builder(
                        UiBuilder::new()
                            .max_rect(right)
                            .layout(Layout::right_to_left(Align::Center)),
                        |ui| {
                            if self.mode == Mode::Edit {
                                self.panel_button(ui, false);
                                ui.add_space(4.0);
                            }
                            if ui
                                .add(
                                    Button::new("Export")
                                        .fill(p.raise)
                                        .stroke(Stroke::new(LINE, p.line))
                                        .min_size(vec2(70.0, 28.0)),
                                )
                                .hint("Export (Ctrl+E)")
                                .clicked()
                            {
                                Dialog::export(self);
                            }
                            ui.add_space(8.0);
                            let tip = "Settings (Ctrl+,)";
                            if icon_button(ui, Icon::Gear, "", false, tip).clicked() {
                                self.dialog = Some(Dialog::Settings);
                            }
                            ui.add_space(6.0);
                            if sun_moon(ui) {
                                self.toggle_theme();
                            }
                            ui.add_space(8.0);
                            if icon_button(ui, Icon::Redo, "", false, "Redo (Ctrl+Shift+Z)")
                                .clicked()
                            {
                                self.undo(true);
                            }
                            if icon_button(ui, Icon::Undo, "", false, "Undo (Ctrl+Z)").clicked() {
                                self.undo(false);
                            }
                            ui.min_rect().left()
                        },
                    )
                    .inner;
                self.file_title(ui, r, left_end + 12.0, right_end - 12.0);
                if !MAC {
                    self.window_buttons(ui, r, max);
                }
                ui.allocate_rect(r, Sense::hover());
            });
    }
    /// Photo name in the middle of the window, if it fits between the buttons.
    fn file_title(&self, ui: &Ui, r: Rect, from: f32, to: f32) {
        let p = pal(ui);
        let Some(x) = self
            .cur
            .filter(|_| self.mode == Mode::Edit)
            .and_then(|c| self.photo(c))
        else {
            return;
        };
        let mut job = text::LayoutJob::default();
        let mut add =
            |t: String, f: FontId, c: Color32| job.append(&t, 0.0, TextFormat::simple(f, c));
        add(format!("{}.{}", x.name(), x.ext()), bold(12.5), p.ink);
        add(format!("   {}", x.trip), FontId::proportional(12.5), p.dim);
        let l = self.list();
        if let Some(i) = l.iter().position(|i| *i == x.id) {
            let t = format!("   {} of {}", i + 1, l.len());
            add(t, FontId::proportional(12.5), p.dim);
        }
        let g = ui.painter().layout_job(job);
        let left = r.center().x - g.size().x / 2.0;
        if left > from && left + g.size().x < to {
            ui.painter()
                .galley(pos2(left, r.center().y - g.size().y / 2.0), g, p.ink);
        }
    }
    /// Progress of an import or export.
    fn job(&mut self, ui: &mut Ui) {
        let p = pal(ui);
        let reading = self
            .follow
            .busy
            .as_ref()
            .filter(|b| b.2 > 0)
            .map(|b| (b.1, b.2));
        let (what, done, total) = match (self.work.long_job, reading) {
            (Some(j), _) => j,
            (None, Some((done, total))) => ("Reading linked folder", done, total),
            _ => return,
        };
        ui.add_space(12.0);
        ui.label(format!("{what} {done} of {total}"));
        ui.add(
            ProgressBar::new(done as f32 / total.max(1) as f32)
                .desired_width(110.0)
                .desired_height(4.0)
                .fill(p.ink),
        );
        if line_button(ui, "Stop").clicked() {
            if self.work.long_job.is_some() {
                self.work
                    .stop
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            } else {
                self.stop_following();
            }
        }
    }
    fn window_buttons(&mut self, ui: &Ui, r: Rect, max: bool) {
        let p = pal(ui);
        let list = [
            (Icon::Minimise, "Minimise"),
            if max {
                (Icon::Restore, "Restore")
            } else {
                (Icon::Maximise, "Maximise")
            },
            (Icon::Close, "Close"),
        ];
        for (i, (ic, name)) in list.into_iter().enumerate() {
            let w = BUTTONS / 3.0;
            let q = Rect::from_min_size(
                pos2(r.right() - BUTTONS + w * i as f32, r.top()),
                vec2(w, r.height()),
            );
            let s = ui.interact(q, ui.scope_id().with(("window", i)), Sense::click());
            s.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
            let t = ui.ctx().animate_bool_responsive(s.id, s.hovered());
            let close = i == 2;
            let fill = if close {
                Color32::from_rgb(0xd9, 0x3f, 0x3f)
            } else {
                p.track.gamma_multiply(0.55)
            };
            let pill = Rect::from_center_size(q.center(), vec2(36.0, 28.0));
            ui.painter()
                .rect_filled(pill, ROUND, fill.gamma_multiply(t));
            let ink = if close && s.hovered() {
                Color32::WHITE
            } else {
                p.ink
            };
            icon(
                ui.painter(),
                Rect::from_center_size(q.center(), Vec2::splat(15.0)),
                ic,
                ink,
            );
            if s.clicked() {
                ui.ctx().send_viewport_cmd(match i {
                    0 => ViewportCommand::Minimized(true),
                    1 => ViewportCommand::Maximized(!max),
                    _ => ViewportCommand::Close,
                });
            }
        }
    }
    /// The window has no system frame, so its edges are handled here.
    pub fn resize_edges(&self, ctx: &Context) {
        if MAC {
            return;
        }
        let (max, at, press) = ctx.input(|i| {
            (
                i.viewport().maximized.unwrap_or(false),
                i.pointer.latest_pos(),
                i.pointer.primary_pressed(),
            )
        });
        let Some(at) = at.filter(|_| !max && !self.full) else {
            return;
        };
        let r = ctx.content_rect();
        let (n, s, w, e) = (
            at.y < r.top() + 5.0,
            at.y > r.bottom() - 5.0,
            at.x < r.left() + 5.0,
            at.x > r.right() - 5.0,
        );
        use ResizeDirection::*;
        let (d, c) = match (n, s, w, e) {
            (true, _, true, _) => (NorthWest, CursorIcon::ResizeNwSe),
            (true, _, _, true) => (NorthEast, CursorIcon::ResizeNeSw),
            (_, true, true, _) => (SouthWest, CursorIcon::ResizeNeSw),
            (_, true, _, true) => (SouthEast, CursorIcon::ResizeNwSe),
            (true, ..) => (North, CursorIcon::ResizeVertical),
            (_, true, ..) => (South, CursorIcon::ResizeVertical),
            (_, _, true, _) => (West, CursorIcon::ResizeHorizontal),
            (_, _, _, true) => (East, CursorIcon::ResizeHorizontal),
            _ => return,
        };
        ctx.set_cursor_icon(c);
        if press {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(d));
        }
    }
    /// The button in the top bar that opens or closes a side panel.
    fn panel_button(&mut self, ui: &mut Ui, left: bool) {
        let open = if left { self.left } else { self.right };
        let (i, side) = if left {
            (Icon::PanelLeft, "left")
        } else {
            (Icon::PanelRight, "right")
        };
        let tip = format!(
            "{} the {side} panel. Tab changes both.",
            if open { "Hide" } else { "Show" }
        );
        if icon_button_dim(ui, i, "", false, &tip, !open).clicked() {
            if left {
                self.left ^= true;
            } else {
                self.right ^= true;
            }
            self.keep_panels();
        }
    }
    /// The edge of a side panel. Drag it to change the width. Double-click for the normal width.
    pub fn panel_edge(&mut self, ui: &Ui, area: Rect, left: bool) {
        let n = usize::from(!left);
        if !(if left { self.left } else { self.right }) {
            return;
        }
        let x = if left { area.left() } else { area.right() };
        let r = Rect::from_x_y_ranges(x - 5.0..=x + 5.0, area.y_range());
        let s = ui.interact(
            r,
            ui.scope_id().with(("edge", left)),
            Sense::click_and_drag(),
        );
        s.widget_info(|| WidgetInfo::labeled(Role::Splitter, true, "Panel width"));
        if s.hovered() || s.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
            // A short soft handle, not a line over the full height.
            let grip = Rect::from_center_size(pos2(x, area.center().y), vec2(4.0, 44.0));
            let p = pal(ui);
            let c = if s.dragged() { p.dim } else { p.track };
            ui.painter().rect_filled(grip, 2.0, c);
        }
        let (min, normal, max) = PANELS[n];
        if s.double_clicked() {
            self.widths[n] = normal;
        } else if s.dragged()
            && let Some(m) = s.interact_pointer_pos()
        {
            // The photo always keeps some room.
            let other = if left { self.right } else { self.left };
            let used = if other && self.mode == Mode::Edit {
                self.widths[1 - n]
            } else {
                0.0
            };
            let all = ui.ctx().content_rect();
            let w = if left {
                m.x - all.left()
            } else {
                all.right() - m.x
            };
            self.widths[n] = w
                .clamp(min, max.min(all.width() - used - 320.0).max(min))
                .round();
        }
        if s.drag_stopped() || s.double_clicked() {
            let v = format!("{} {}", self.widths[0], self.widths[1]);
            let r = self.cat.set_setting("widths", &v);
            self.check(r);
        }
    }
    pub fn toggle_panels(&mut self) {
        let show = !(self.left || self.right);
        (self.left, self.right) = (show, show);
        self.keep_panels();
    }
    fn keep_panels(&mut self) {
        let v = format!("{}{}", self.left as u8, self.right as u8);
        let r = self.cat.set_setting("panels", &v);
        self.check(r);
    }
}
