//! Shows what joining repeated steps does to a COPY of a library, and checks that no photo changes.
//! cargo run --release -p photo-catalog --example tidy -- <copy of library.db>
use photo_catalog::Catalog;
fn main() -> anyhow::Result<()> {
    let file = std::env::args().nth(1).expect("a copy of a library file");
    let c = Catalog::open(std::path::Path::new(&file))?;
    let (mut before, mut after, mut photos) = (0, 0, 0);
    for p in c.photos()? {
        let old = c.history(p.id)?;
        let mut new = old.clone();
        photos += usize::from(new.tidy());
        before += old.commits().len();
        after += new.commits().len();
        let ends = |h: &photo_core::History| -> Vec<_> {
            let v = h.versions().iter();
            v.map(|v| (v.name.clone(), h.commits()[v.tip()].edit.clone()))
                .collect()
        };
        assert!(
            old.current() == new.current() && ends(&old) == ends(&new),
            "{}",
            p.name()
        );
    }
    println!(
        "{before} steps become {after}, in {photos} photos. All pictures and versions stay the same."
    );
    Ok(())
}
