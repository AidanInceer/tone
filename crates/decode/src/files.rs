//! Moving files without ever replacing one that is already there.
use std::{io, path::Path};

/// Moves or renames a file or a folder on the same drive. If something has the new name already, it
/// changes nothing and returns `AlreadyExists`. To another drive it returns `CrossesDevices`.
/// A file that is only in the cloud stays there, and is not downloaded.
#[cfg(windows)]
pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use windows::{
        Win32::Storage::FileSystem::{MOVE_FILE_FLAGS, MoveFileExW},
        core::HSTRING,
    };
    // Long paths need this prefix, and it does not accept forward slashes.
    let long = |p: &Path| {
        let t = p.to_string_lossy().replace('/', "\\");
        if t.len() > 240 && t.as_bytes().get(1) == Some(&b':') {
            HSTRING::from(format!(r"\\?\{t}"))
        } else {
            HSTRING::from(t)
        }
    };
    // SAFETY: the call only reads the two strings, which live until it returns.
    unsafe { MoveFileExW(&long(from), &long(to), MOVE_FILE_FLAGS(0)) }
        .map_err(|e| io::Error::from_raw_os_error(e.code().0 & 0xffff))
}
#[cfg(not(windows))]
pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::unix::fs::MetadataExt;
    // "people" to "People" is the same folder on most Macs, so nothing can be in the way.
    let low = |p: &Path| p.to_string_lossy().to_lowercase();
    if low(from) == low(to)
        && let (Ok(a), Ok(b)) = (std::fs::metadata(from), std::fs::metadata(to))
        && (a.dev(), a.ino()) == (b.dev(), b.ino())
    {
        return std::fs::rename(from, to);
    }
    // Reserve the name first, because a plain rename replaces a file that is there.
    let dir = from.is_dir();
    if dir {
        std::fs::create_dir(to)?;
    } else {
        std::fs::File::create_new(to)?;
    }
    std::fs::rename(from, to).inspect_err(|_| {
        let _ = if dir {
            std::fs::remove_dir(to)
        } else {
            std::fs::remove_file(to)
        };
    })
}
/// Copies a file to a name that is not in use, checks the size and keeps the time of the last change.
pub fn copy_new(from: &Path, to: &Path) -> io::Result<()> {
    let mut i = std::fs::File::open(from)?;
    let m = i.metadata()?;
    let mut o = std::fs::File::create_new(to)?;
    let r = io::copy(&mut i, &mut o).and_then(|n| {
        if n != m.len() {
            return Err(io::Error::other("The copy is incomplete"));
        }
        if let Ok(t) = m.modified() {
            o.set_modified(t)?;
        }
        o.sync_all()
    });
    drop(o);
    r.inspect_err(|_| {
        let _ = std::fs::remove_file(to);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_is_replaced() {
        let d = std::env::temp_dir().join(format!("tone-move-{}", std::process::id()));
        std::fs::create_dir_all(d.join("sub")).unwrap();
        let (a, b) = (d.join("a.txt"), d.join("sub/b.txt"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        for f in [move_new, copy_new] {
            assert_eq!(f(&a, &b).unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        }
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b");
        let c = d.join("sub/c.txt");
        copy_new(&a, &c).unwrap();
        let time = |p: &Path| std::fs::metadata(p).unwrap().modified().unwrap();
        assert_eq!(time(&a), time(&c));
        move_new(&a, &d.join("d.txt")).unwrap();
        assert!(!a.exists() && d.join("d.txt").exists());
        // A folder moves with all that is in it.
        move_new(&d.join("sub"), &d.join("new")).unwrap();
        assert!(d.join("new/c.txt").exists() && !d.join("sub").exists());
        std::fs::create_dir(d.join("other")).unwrap();
        assert!(move_new(&d.join("new"), &d.join("other")).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
