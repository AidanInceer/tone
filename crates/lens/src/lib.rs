//! Lens profiles from the Lensfun project, and a way to measure colour fringes in a photo.
//! Lensfun code: LGPL-3.0. Lensfun lens data: CC BY-SA 3.0, by the Lensfun contributors.
mod fringe;
mod level;
pub use fringe::measure;
pub use level::{Straight, straighten};

use lensfun::{Camera, Database, Lens, Modifier};
use photo_core::lens::LensFit;
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};

fn data() -> &'static Database {
    static DATA: OnceLock<Database> = OnceLock::new();
    DATA.get_or_init(|| Database::load_bundled().unwrap_or_default())
}
/// Reads the lens list. It takes a moment, so call this in the background before the first use.
pub fn warm() {
    data();
}
/// What the photo file says about how it was taken.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shot {
    pub camera: String,
    pub lens: String,
    pub focal: Option<f32>,
    pub aperture: Option<f32>,
}
fn camera(name: &str) -> Option<&'static Camera> {
    let maker = name.split(' ').next()?;
    let model = name[maker.len()..].trim();
    let of = |m| data().find_cameras(Some(maker), m).first().copied();
    of(name).or_else(|| of(model))
}
/// True if the lens goes on this camera, also with a mount that takes older lenses.
fn fits(l: &Lens, mount: &str) -> bool {
    let also = data()
        .mounts
        .iter()
        .find(|m| m.name == mount)
        .map(|m| &m.compat);
    l.mounts
        .iter()
        .any(|m| m == mount || also.is_some_and(|a| a.contains(m)))
}
/// Names of all lenses that fit this camera.
pub fn lenses(camera_name: &str) -> Vec<String> {
    let mount = camera(camera_name).map(|c| &c.mount);
    let good = |l: &&Lens| mount.is_none_or(|m| fits(l, m)) && !l.calib_distortion.is_empty();
    let mut v: Vec<String> = data()
        .lenses
        .iter()
        .filter(good)
        .map(|l| l.model.clone())
        .collect();
    v.sort_by_key(|n| n.to_lowercase());
    v.dedup();
    v
}
/// Letters and digits only, so that "EF70-200mm +1.4x" and "EF 70-200mm + 1.4x" are equal.
fn plain(s: &str) -> String {
    let s = s
        .to_lowercase()
        .replace("canon", "")
        .replace("nikon", "")
        .replace("sony", "");
    s.chars()
        .filter(|c| c.is_alphanumeric() || *c == '+')
        .collect()
}
fn find(shot: &Shot, chosen: Option<&str>) -> Option<(&'static Lens, f32)> {
    let cam = camera(&shot.camera);
    let crop = cam.map_or(1.0, |c| c.crop_factor);
    if let Some(n) = chosen {
        let all = data().lenses.iter().filter(|l| l.model == n);
        let on = |l: &&Lens| cam.is_some_and(|c| fits(l, &c.mount));
        // Data from a smaller sensor does not reach the corners of a larger one.
        let best = |a: &&Lens| (on(a), a.crop_factor <= crop * 1.04);
        return all.max_by_key(best).map(|l| (l, crop));
    }
    if shot.lens.trim().is_empty() || cam.is_none() {
        return None;
    }
    let want = plain(&shot.lens);
    let list = data().find_lenses(cam, &shot.lens);
    // Only an exact name is safe. A similar lens can have very different errors.
    let l = list
        .into_iter()
        .filter(|l| plain(&l.model) == want)
        .max_by_key(|l| (l.crop_factor <= crop * 1.04, !l.calib_distortion.is_empty()))
        .or_else(|| {
            let same = |l: &&Lens| fits(l, &cam.unwrap().mount) && plain(&l.model) == want;
            data().lenses.iter().find(same)
        })?;
    Some((l, crop))
}
/// Finds the correction for a photo. `chosen` is a name from `lenses`, for photos that do not name their lens.
pub fn fit(shot: &Shot, chosen: Option<&str>) -> Option<LensFit> {
    static KNOWN: Mutex<Option<HashMap<String, Option<LensFit>>>> = Mutex::new(None);
    let key = format!("{shot:?}{chosen:?}");
    if let Some(f) = KNOWN.lock().unwrap().get_or_insert_default().get(&key) {
        return f.clone();
    }
    let f = find(shot, chosen).and_then(|(l, crop)| numbers(l, crop, shot, chosen.is_some()));
    KNOWN
        .lock()
        .unwrap()
        .get_or_insert_default()
        .insert(key, f.clone());
    f
}
fn numbers(l: &Lens, crop: f32, shot: &Shot, chosen: bool) -> Option<LensFit> {
    let mut l = l.clone();
    (l.center_x, l.center_y) = (0.0, 0.0);
    let focal = shot.focal.unwrap_or((l.focal_min * l.focal_max).sqrt());
    let (w, h) = (6001u32, 4001u32);
    // `false` removes the lens errors. The guide of the library says the opposite, but the test below
    // and measured photos show it.
    let mut m = Modifier::new(&l, focal, crop, w, h, false);
    let bend = m.enable_distortion_correction(&l);
    let fringe = m.enable_tca_correction(&l);
    // Most lens data was measured far away. The files do not say the distance.
    let dark = m.enable_vignetting_correction(&l, shot.aperture.unwrap_or(8.0), 1000.0);
    if !(bend || fringe || dark) {
        return None;
    }
    let (cx, cy) = (3000.0f32, 2000.0f32);
    let far = cx.hypot(cy);
    let radius = |x: f32, y: f32| (x - cx).hypot(y - cy) / far;
    let steps: Vec<f32> = (1..=50).map(|i| i as f32 / 50.0).collect();
    let mut rows: [Vec<f64>; 4] = Default::default();
    for t in &steps {
        let (x, y) = (cx + cx * t, cy + cy * t);
        let mut c = [x, y];
        if bend {
            m.apply_geometry_distortion(x, y, 1, 1, &mut c);
        }
        rows[0].push((radius(c[0], c[1]) / t) as f64);
        let mut c = [x, y, x, y, x, y];
        if fringe {
            m.apply_subpixel_distortion(x, y, 1, 1, &mut c);
        }
        let green = radius(c[2], c[3]);
        rows[1].push((radius(c[0], c[1]) / green) as f64);
        rows[2].push((radius(c[4], c[5]) / green) as f64);
        let mut p = [1.0f32; 3];
        if dark {
            m.apply_color_modification_f32(&mut p, x, y, 1, 1, 3);
        }
        rows[3].push(1.0 / p[1].clamp(0.2, 20.0) as f64 - 1.0);
    }
    let power = |ps: &[i32], r: &[f64]| solve(&steps, ps, r);
    let get = |v: Vec<f64>, i: usize| v.get(i).copied().unwrap_or(0.0) as f32;
    let (d, r, b, v) = (
        power(&[0, 1, 2, 3, 4], &rows[0]),
        power(&[0, 1, 2], &rows[1]),
        power(&[0, 1, 2], &rows[2]),
        power(&[2, 4, 6], &rows[3]),
    );
    let three = |v: &Vec<f64>| std::array::from_fn(|i| get(v.clone(), i));
    let none = [1.0, 0.0, 0.0];
    Some(LensFit {
        name: l.model.clone(),
        chosen,
        distortion: if bend {
            std::array::from_fn(|i| get(d.clone(), i))
        } else {
            [1.0, 0.0, 0.0, 0.0, 0.0]
        },
        red: if fringe { three(&r) } else { none },
        blue: if fringe { three(&b) } else { none },
        vignette: if dark { three(&v) } else { [0.0; 3] },
    })
}
/// Least squares for a sum of powers of r.
fn solve(r: &[f32], powers: &[i32], y: &[f64]) -> Vec<f64> {
    let n = powers.len();
    let mut a = vec![vec![0.0f64; n + 1]; n];
    for (r, y) in r.iter().zip(y) {
        let p: Vec<f64> = powers.iter().map(|k| (*r as f64).powi(*k)).collect();
        for i in 0..n {
            for j in 0..n {
                a[i][j] += p[i] * p[j];
            }
            a[i][n] += p[i] * y;
        }
    }
    for i in 0..n {
        let k = (i..n)
            .max_by(|x, y| a[*x][i].abs().total_cmp(&a[*y][i].abs()))
            .unwrap();
        a.swap(i, k);
        let top = a[i].clone();
        for (j, row) in a.iter_mut().enumerate().filter(|x| x.0 != i) {
            let _ = j;
            let f = row[i] / top[i];
            for c in i..=n {
                row[c] -= f * top[c];
            }
        }
    }
    (0..n).map(|i| a[i][n] / a[i][i]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use photo_core::lens::poly;
    fn shot(lens: &str, focal: f32, aperture: f32) -> Shot {
        Shot {
            camera: "Canon EOS 90D".into(),
            lens: lens.into(),
            focal: Some(focal),
            aperture: Some(aperture),
        }
    }
    #[test]
    fn finds_common_lenses_by_their_file_names() {
        for (l, f) in [
            ("EF 24-70mm f/2.8L II USM", 24.0),
            ("EF 24-70mm f/4L IS USM", 24.0),
            ("EF 70-200mm f/2.8L IS II USM", 200.0),
            ("EF 70-200mm f/4L IS USM", 200.0),
            ("EF-S 18-135mm f/3.5-5.6 IS USM", 22.0),
        ] {
            let x = fit(&shot(l, f, 4.0), None).unwrap_or_else(|| panic!("no profile for {l}"));
            // A real lens bends less than 8% and loses less than 4 stops.
            for i in 0..=10 {
                let r = i as f32 / 10.0;
                assert!((poly(&x.distortion, r) - 1.0).abs() < 0.08, "{l} {x:?}");
                assert!((poly(&x.red, r) - 1.0).abs() < 0.004, "{l} {x:?}");
                let v =
                    1.0 + r * r * (x.vignette[0] + r * r * (x.vignette[1] + r * r * x.vignette[2]));
                assert!((0.06..=1.05).contains(&v), "{l} {r} {v} {x:?}");
            }
        }
        assert!(fit(&shot("Imaginary 50mm f/1", 50.0, 1.0), None).is_none());
        assert!(fit(&shot("", 50.0, 1.0), None).is_none());
    }
    #[test]
    fn corrections_go_in_the_right_direction() {
        // At 24 mm this lens bends lines outwards (barrel), so the corners must be read from further in.
        let x = fit(&shot("EF 24-70mm f/2.8L II USM", 24.0, 2.8), None).unwrap();
        assert!(poly(&x.distortion, 1.0) < poly(&x.distortion, 0.3), "{x:?}");
        // The corners are darker than the middle.
        assert!(x.vignette.iter().sum::<f32>() < -0.05, "{x:?}");
    }
    #[test]
    fn the_short_formula_matches_lensfun() {
        let s = shot("EF 24-70mm f/2.8L II USM", 24.0, 2.8);
        let (l, crop) = find(&s, None).unwrap();
        let x = fit(&s, None).unwrap();
        let mut m = Modifier::new(l, 24.0, crop, 6001, 4001, false);
        assert!(m.enable_distortion_correction(l));
        for (px, py) in [(4500.0f32, 2700.0f32), (100.0, 3900.0), (3000.0, 50.0)] {
            let mut c = [0.0; 2];
            m.apply_geometry_distortion(px, py, 1, 1, &mut c);
            let (dx, dy) = (px - 3000.0, py - 2000.0);
            let s = poly(&x.distortion, dx.hypot(dy) / 3000f32.hypot(2000.0));
            let gap = (dx * s + 3000.0 - c[0]).hypot(dy * s + 2000.0 - c[1]);
            assert!(gap < 0.25, "{gap} px at {px} {py}");
        }
    }
    #[test]
    fn a_chosen_lens_works_without_file_data() {
        let all = lenses("Canon EOS 90D");
        assert!(all.len() > 100, "{}", all.len());
        let name = all.iter().find(|n| n.contains("50mm")).unwrap();
        assert!(fit(&Shot::default(), Some(name)).is_some_and(|f| f.chosen));
    }
}
