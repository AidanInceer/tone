//! Adds a model file as Tone does, lets it do its job on one photo, and saves a crop from before and after.
//! addon <empty folder> <model file or -> <photo> <out.png>
use half::f16;
use image::{Rgb, RgbImage, imageops};
use photo_ai::{Task, models};
use photo_decode::*;
use std::{path::Path, time::Instant};

fn main() -> anyhow::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    models::keep_in(Path::new(&a[1]));
    let photo = Path::new(&a[3]);
    let task: Task = models::noise_in(photo);
    if a[2] != "-" {
        let (id, name) = models::add(Path::new(&a[2]))?;
        println!("added {name} as {id}");
        models::choose(task, Some(id));
    }
    println!("{}: {:?}", task.label(), models::chosen(task).map(|m| m.id));
    let before = load(photo, Quality::Full)?;
    let mut after = load(photo, Quality::Full)?;
    let t = Instant::now();
    photo_ai::reduce_noise(photo, &mut after, 1.0)?;
    println!("{:.1?} on {:?}", t.elapsed(), photo_ai::device());
    let (x0, y0) = (before.width * 6 / 10, before.height * 8 / 10);
    let crop = |i: &LinearImage| {
        RgbImage::from_fn(500, 400, |x, y| {
            let p = i.pixels[(y0 + y as usize) * i.width + x0 + x as usize];
            let v = |c: f16| ((c.to_f32() * 2.0).clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
            Rgb([v(p[0]), v(p[1]), v(p[2])])
        })
    };
    let mut out = RgbImage::new(1010, 400);
    imageops::overlay(&mut out, &crop(&before), 0, 0);
    imageops::overlay(&mut out, &crop(&after), 510, 0);
    out.save(&a[4])?;
    Ok(())
}
