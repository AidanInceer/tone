//! What is different on Windows, macOS and Linux: folders, fonts, key names and the file browser.
use std::path::{Path, PathBuf};

pub const MAC: bool = cfg!(target_os = "macos");
/// For "Same as Windows".
pub const NAME: &str = if cfg!(windows) {
    "Windows"
} else if MAC {
    "macOS"
} else {
    "system"
};
pub const SHOW_FOLDER: &str = if cfg!(windows) {
    "Show in Explorer"
} else if MAC {
    "Show in Finder"
} else {
    "Show in files"
};

/// The user's own folder.
pub fn home() -> PathBuf {
    let k = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(k).unwrap_or_else(|| ".".into()).into()
}
/// The folder for the library. On Windows it keeps the app's first name, so that existing libraries stay in place.
pub fn data() -> PathBuf {
    let set = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty());
    if cfg!(windows) {
        PathBuf::from(set("LOCALAPPDATA").unwrap_or_else(|| ".".into())).join("PhotoEditor")
    } else if MAC {
        home().join("Library/Application Support/Tone")
    } else {
        set("XDG_DATA_HOME")
            .map_or_else(|| home().join(".local/share"), PathBuf::from)
            .join("tone")
    }
}
/// Opens a web page in the user's browser. Tone itself stays offline.
pub fn open_link(url: &str) -> std::io::Result<()> {
    // An add-on can name its own page, so only web addresses are allowed.
    let ok = url.starts_with("https://") && !url.contains([' ', '"', '\'', '<', '>']);
    if !ok {
        return Err(std::io::Error::other("this is not a web address"));
    }
    open_folder(Path::new(url))
}
/// Opens a text file in a text editor.
pub fn open_text(f: &Path) -> std::io::Result<()> {
    let mut c = if cfg!(windows) {
        std::process::Command::new("notepad.exe")
    } else if MAC {
        let mut c = std::process::Command::new("open");
        c.arg("-t");
        c
    } else {
        std::process::Command::new("xdg-open")
    };
    c.arg(f).spawn().map(|_| ())
}
/// Opens a folder in the file browser of the system.
pub fn open_folder(f: &Path) -> std::io::Result<()> {
    let program = if cfg!(windows) {
        "explorer.exe"
    } else if MAC {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(f)
        .spawn()
        .map(|_| ())
}
/// Text with the key names of this system.
pub fn keys(t: &str) -> String {
    if MAC {
        t.replace("Ctrl+", "Cmd+").replace("Alt+", "Option+")
    } else {
        t.into()
    }
}
/// Memory cards and cameras that are connected now: the folders with photos on them.
pub fn cards() -> Vec<PathBuf> {
    let disks: Vec<PathBuf> = if cfg!(windows) {
        ('D'..='Z')
            .map(|c| PathBuf::from(format!("{c}:\\")))
            .collect()
    } else {
        let below = |d: PathBuf| {
            let all = std::fs::read_dir(d).into_iter().flatten().flatten();
            all.map(|f| f.path()).collect::<Vec<_>>()
        };
        if MAC {
            below("/Volumes".into())
        } else {
            // /media/<user>/<card>, /run/media/<user>/<card> or /media/<card>.
            let top = [below("/media".into()), below("/run/media".into())].concat();
            let next: Vec<_> = top.iter().cloned().flat_map(below).collect();
            [top, next].concat()
        }
    };
    let dcim = disks.into_iter().map(|d| d.join("DCIM"));
    dcim.filter(|d| d.is_dir()).collect()
}
/// A font of the system, and its weight if one file holds all weights.
pub struct Font {
    pub file: PathBuf,
    pub weight: Option<f32>,
}
/// The first font that exists, normal or bold. Without one, the app uses its built-in font.
pub fn font(bold: bool) -> Option<Font> {
    let mut list: Vec<(PathBuf, Option<f32>)> = vec![];
    if cfg!(windows) {
        let dir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        let dir = PathBuf::from(dir).join("Fonts");
        let names: &[&str] = if bold {
            &["seguisb.ttf", "segoeuib.ttf"]
        } else {
            &["segoeui.ttf"]
        };
        list.extend(names.iter().map(|n| (dir.join(n), None)));
    } else if MAC {
        let dir = Path::new("/System/Library/Fonts");
        let weight = if bold { 600.0 } else { 400.0 };
        list.push((dir.join("SFNS.ttf"), Some(weight)));
        let other = if bold { "Arial Bold.ttf" } else { "Arial.ttf" };
        list.push((dir.join("Supplemental").join(other), None));
    } else {
        let names: [&str; 9] = if bold {
            [
                "truetype/ubuntu/Ubuntu-M.ttf",
                "opentype/cantarell/Cantarell-Bold.otf",
                "truetype/noto/NotoSans-Bold.ttf",
                "noto/NotoSans-Bold.ttf",
                "google-noto/NotoSans-Bold.ttf",
                "truetype/liberation/LiberationSans-Bold.ttf",
                "truetype/dejavu/DejaVuSans-Bold.ttf",
                "dejavu-sans-fonts/DejaVuSans-Bold.ttf",
                "TTF/DejaVuSans-Bold.ttf",
            ]
        } else {
            [
                "truetype/ubuntu/Ubuntu-R.ttf",
                "opentype/cantarell/Cantarell-Regular.otf",
                "truetype/noto/NotoSans-Regular.ttf",
                "noto/NotoSans-Regular.ttf",
                "google-noto/NotoSans-Regular.ttf",
                "truetype/liberation/LiberationSans-Regular.ttf",
                "truetype/dejavu/DejaVuSans.ttf",
                "dejavu-sans-fonts/DejaVuSans.ttf",
                "TTF/DejaVuSans.ttf",
            ]
        };
        list.extend(names.map(|n| (Path::new("/usr/share/fonts").join(n), None)));
    }
    list.into_iter()
        .find(|f| f.0.is_file())
        .map(|(file, weight)| Font { file, weight })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders_and_keys_fit_the_system() {
        assert!(home().is_dir());
        assert!(
            data().starts_with(home())
                || cfg!(windows)
                || std::env::var_os("XDG_DATA_HOME").is_some()
        );
        let k = keys("Undo (Ctrl+Z)");
        assert_eq!(k, if MAC { "Undo (Cmd+Z)" } else { "Undo (Ctrl+Z)" });
        // Both fonts come from the same family, or both are built in.
        assert_eq!(font(false).is_some(), font(true).is_some());
    }
}
