//! Exports photos with and without a size limit: time, file size and pixels.
//! cargo run --release -p photo-export --example limit -- <megabytes> <photos>
use photo_core::EditState;
use photo_export::{Format, Settings, export};
use photo_render::Renderer;
use std::time::Instant;
fn main() -> anyhow::Result<()> {
    let mut a = std::env::args().skip(1);
    let mb: f32 = a.next().expect("megabytes").parse()?;
    let r = Renderer::headless()?;
    let folder = std::env::temp_dir().join(format!("tone-limit-{}", std::process::id()));
    for f in a {
        for limit in [None, Some(mb)] {
            let set = Settings {
                format: Format::Jpeg,
                quality: 92,
                limit,
                long_edge: None,
                folder: folder.clone(),
                template: String::new(),
                camera_data: true,
            };
            let t = Instant::now();
            let o = export(&r, f.as_ref(), &EditState::default(), &set, "x")?;
            println!(
                "limit {limit:?}: {:.2} MB in {:.2} s, fewer pixels {:?}",
                std::fs::metadata(&o.path)?.len() as f32 / 1e6,
                t.elapsed().as_secs_f32(),
                o.shrunk
            );
        }
    }
    std::fs::remove_dir_all(folder)?;
    Ok(())
}
