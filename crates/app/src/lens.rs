//! Lens corrections: the panel, and the choice of the right profile for each photo.
use crate::{app::*, panels::Edit, theme::Icon, widgets::*, work::Job};
use eframe::egui::*;
use photo_catalog::Photo;
use photo_core::{EditState, Param, lens::FRINGE};
use photo_lens::Shot;

fn shot(p: &Photo) -> Shot {
    Shot {
        camera: p.camera.clone(),
        lens: p.lens.clone(),
        focal: p.focal,
        aperture: p.aperture,
    }
}
impl App {
    /// Finds the lens numbers for this photo. Edits that come from another photo have the numbers of its lens.
    pub fn fit_lens(&self, id: i64, e: &mut EditState) {
        if !(e.lens_profile || e.lens_ca) {
            e.lens = None;
            return;
        }
        let Some(p) = self.photo(id) else { return };
        let s = shot(p);
        let chosen = e.lens.as_ref().filter(|l| l.chosen).map(|l| l.name.clone());
        // The lens that the file names wins, except where the user chose another one for this photo.
        e.lens = photo_lens::fit(&s, None).or_else(|| photo_lens::fit(&s, chosen.as_deref()));
    }
    /// Edited RAW photos that do not have the lens corrections from Settings, and whose lens is known.
    pub fn lens_missing(&mut self) -> Vec<i64> {
        let [profile, ca] = self.lens_default;
        let raw = |p: &&Photo| p.edited && photo_decode::is_raw(&p.path);
        let list: Vec<(i64, Shot)> = self
            .photos
            .iter()
            .filter(raw)
            .map(|p| (p.id, shot(p)))
            .collect();
        let lacks = |a: &mut Self, id: i64| {
            let e = a.edit_of(id);
            profile && !e.lens_profile || ca && !e.lens_ca
        };
        list.into_iter()
            .filter(|(id, s)| lacks(self, *id) && photo_lens::fit(s, None).is_some())
            .map(|x| x.0)
            .collect()
    }
    /// Adds the lens corrections from Settings to edited photos. Their lens sliders stay as they are.
    pub fn add_lens(&mut self, ids: &[i64]) {
        let [profile, ca] = self.lens_default;
        self.bulk_with(ids, "Lens corrections", |a, id, e| {
            e.lens_profile |= profile;
            e.lens_ca |= ca;
            a.fit_lens(id, e);
        });
    }
    pub fn lens_body(&mut self, ui: &mut Ui, d: &mut Edit) {
        let Some(p) = self.cur.and_then(|c| self.photo(c)).cloned() else {
            return;
        };
        let s = shot(&p);
        let known = photo_lens::fit(&s, None);
        let have = d.e.lens.clone().or_else(|| known.clone());
        let on = have.is_some();
        let mut hit = None;
        ui.add_enabled_ui(on, |ui| {
            let (mut a, mut b) = (d.e.lens_profile && on, d.e.lens_ca && on);
            let tip = "Straightens lines and brightens dark corners";
            if check(ui, &mut a, "Use lens profile", tip) {
                hit = Some((
                    a,
                    b,
                    if a {
                        "Lens profile on"
                    } else {
                        "Lens profile off"
                    },
                ));
            }
            let tip = "Removes red, green and blue edges that the lens makes";
            if check(ui, &mut b, "Remove chromatic aberration", tip) {
                let t = if b {
                    "Aberration removed"
                } else {
                    "Aberration kept"
                };
                hit = Some((a, b, t));
            }
        });
        if let Some((a, b, t)) = hit {
            (d.e.lens_profile, d.e.lens_ca) = (a, b);
            d.e.lens = if a || b {
                have.clone()
            } else {
                have.clone().filter(|l| l.chosen)
            };
            d.note(Act::Done, |_| t.into());
        }
        ui.add_space(6.0);
        boxed(ui);
        let text = match (&have, p.lens.is_empty()) {
            (Some(l), _) => l.name.clone(),
            (None, true) => "Choose a lens".into(),
            (None, false) => format!("No profile for {}", p.lens),
        };
        let mut choice = None;
        ComboBox::from_id_salt("lens")
            .width(ui.available_width())
            .selected_text(text)
            .truncate()
            .height(320.0)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                let id = Id::unique("lens search");
                let mut find: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
                let t = TextEdit::singleline(&mut find).hint_text("Search, for example 24-70");
                ui.add(t.desired_width(f32::INFINITY));
                ui.data_mut(|d| d.insert_temp(id, find.clone()));
                if let Some(k) = &known
                    && ui
                        .selectable_label(false, format!("From the file: {}", k.name))
                        .clicked()
                {
                    choice = Some(None);
                    ui.close();
                }
                let words: Vec<String> = find.to_lowercase().split(' ').map(String::from).collect();
                for n in photo_lens::lenses(&p.camera) {
                    let l = n.to_lowercase();
                    let here = have.as_ref().is_some_and(|h| h.name == n);
                    if words.iter().all(|w| l.contains(w))
                        && ui.selectable_label(here, &n).clicked()
                    {
                        choice = Some(Some(n));
                        ui.close();
                    }
                }
            })
            .response
            .hint("Lens");
        if let Some(c) = choice {
            d.e.lens = photo_lens::fit(&s, c.as_deref());
            if !d.e.lens_ca {
                d.e.lens_profile = true;
            }
            let name = d.e.lens.as_ref().map_or("none".into(), |l| l.name.clone());
            d.note(Act::Done, |_| format!("Lens {name}"));
        }
        if !on {
            let t = "Tone does not know this lens. Choose a similar one, or use the sliders below.";
            ui.label(RichText::new(t).weak().size(11.5));
        }
        ui.add_enabled_ui(d.e.lens_profile && d.e.lens.is_some(), |ui| {
            d.rows(
                ui,
                &[Param::ProfileDistortion, Param::ProfileVignette],
                "Profile",
            );
        });
        sub_head(ui, "Colour fringes");
        d.rows(ui, &[Param::FringeRed, Param::FringeBlue], "Fringe");
        ui.add_space(4.0);
        let busy = self.measuring == self.cur;
        let label = if busy {
            "Measuring"
        } else {
            "Measure from this photo"
        };
        let tip = "Compares edges near the corners and sets the two sliders";
        ui.add_enabled_ui(!busy, |ui| {
            if button_grid(ui, 1, &[(Icon::Pick, label, false, tip)]).is_some() {
                self.measuring = Some(p.id);
                let (id, path) = (p.id, p.path.clone());
                self.work.push(Job::Fringe {
                    id,
                    path,
                    edit: Box::new(d.e.clone()),
                });
            }
        });
        sub_head(ui, "Defringe");
        d.rows(ui, &[Param::DefringePurple, Param::DefringeGreen], "");
        sub_head(ui, "By hand");
        d.rows(
            ui,
            &[
                Param::Distortion,
                Param::LensVignette,
                Param::LensVignetteMid,
            ],
            "Lens",
        );
    }
    /// The answer to "Measure from this photo".
    pub fn measured(&mut self, id: i64, r: anyhow::Result<Option<[f32; 2]>>) {
        self.measuring = None;
        let Some(m) = self.check(r) else { return };
        if self.cur != Some(id) || self.mode != Mode::Edit {
            return;
        }
        let Some([red, blue]) = m else {
            return self.say("This photo has too few clear edges near the corners to measure");
        };
        let mut e = self.edit();
        for (p, k) in [(Param::FringeRed, red), (Param::FringeBlue, blue)] {
            let v = e.get(p) + k / FRINGE * 100.0;
            e.set(p, v.round());
        }
        self.set(e, "Measured colour fringes");
    }
}
