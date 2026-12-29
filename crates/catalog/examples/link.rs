//! Links a folder in a temporary library and checks that no online-only file is downloaded.
//! cargo run --release -p photo-catalog --example link -- <folder> [seconds]
use photo_catalog::{Catalog, scan};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
fn main() -> anyhow::Result<()> {
    let folder = PathBuf::from(std::env::args().nth(1).expect("a folder"));
    let limit = std::env::args()
        .nth(2)
        .map_or(45, |s| s.parse().expect("seconds"));
    let online = || {
        let is = |p: &PathBuf| std::fs::metadata(p).is_ok_and(|m| photo_decode::is_online_only(&m));
        scan(&folder).iter().filter(|p| is(p)).count()
    };
    let file = std::env::temp_dir().join(format!("tone-link-{}.db", std::process::id()));
    let (all, before) = (scan(&folder).len(), online());
    println!("{all} photos, {before} online-only");
    let mut c = Catalog::open(&file)?;
    c.add_link(&folder, "Test")?;
    let (stop, start) = (AtomicBool::new(false), Instant::now());
    let link = &c.links()?[0];
    let r = c.sync(link, &stop, |_, _| {
        if start.elapsed() > Duration::from_secs(limit) {
            stop.store(true, Ordering::Relaxed);
        }
    })?;
    println!(
        "added {}, failed {} in {:.1?}",
        r.added.len(),
        r.failed.len(),
        start.elapsed()
    );
    if let Some((p, e)) = r.failed.first() {
        println!("first failure: {}: {e}", p.display());
    }
    let none = r
        .added
        .iter()
        .filter(|i| c.thumb(**i).ok().flatten().is_none())
        .count();
    println!("without a picture: {none}. Online-only after: {}", online());
    drop(c);
    for end in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{end}", file.display()));
    }
    Ok(())
}
