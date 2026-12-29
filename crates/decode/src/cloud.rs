//! Files that are only online, such as OneDrive files that are not on this PC.
//! Reading such a file downloads all of it, so the library only asks Windows for a small picture.
use image::RgbImage;
use std::path::Path;

/// True if opening the file would download it.
#[cfg(windows)]
pub fn is_online_only(m: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    m.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) != 0
}
#[cfg(not(windows))]
pub fn is_online_only(_: &std::fs::Metadata) -> bool {
    false
}

/// The picture that File Explorer shows for a file. For online files, OneDrive supplies it.
#[cfg(windows)]
pub fn shell_thumbnail(path: &Path, long_edge: u32) -> Option<RgbImage> {
    use windows::{
        Win32::{
            Foundation::SIZE,
            Graphics::Gdi::{
                BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC,
                GetDIBits, GetObjectW, ReleaseDC,
            },
            System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
            UI::Shell::{
                IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
                SIIGBF_THUMBNAILONLY,
            },
        },
        core::{HRESULT, HSTRING},
    };
    struct Com(bool);
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                unsafe { CoUninitialize() }
            }
        }
    }
    // SAFETY: plain calls into the shell. Each handle is released on every path, and the buffer
    // has the size that the header describes.
    unsafe {
        let _com = Com(CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok());
        let item: IShellItemImageFactory =
            // The shell does not accept forward slashes.
            SHCreateItemFromParsingName(&HSTRING::from(path.to_string_lossy().replace('/', "\\")), None).ok()?;
        let size = SIZE {
            cx: long_edge as i32,
            cy: long_edge as i32,
        };
        // The first request often only starts the work. Ask again for a few seconds.
        // OneDrive goes on after that, so a later call succeeds.
        const WAIT: std::time::Duration = std::time::Duration::from_millis(2500);
        const PENDING: HRESULT = HRESULT(0x8004_B205_u32 as i32);
        let start = std::time::Instant::now();
        let bmp = loop {
            match item.GetImage(size, SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK) {
                Ok(b) => break b,
                Err(e) if e.code() == PENDING && start.elapsed() < WAIT => {
                    std::thread::sleep(std::time::Duration::from_millis(120));
                }
                Err(_) => return None,
            }
        };
        let mut info = BITMAP::default();
        let read = GetObjectW(
            bmp.into(),
            size_of::<BITMAP>() as i32,
            Some((&raw mut info).cast()),
        );
        let (w, h) = (info.bmWidth, info.bmHeight.abs());
        let mut out = None;
        if read != 0 && w > 0 && h > 0 && w <= 8192 && h <= 8192 {
            let mut head = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut px = vec![0u8; (w * h * 4) as usize];
            let dc = GetDC(None);
            let rows = GetDIBits(
                dc,
                bmp,
                0,
                h as u32,
                Some(px.as_mut_ptr().cast()),
                &mut head,
                DIB_RGB_COLORS,
            );
            ReleaseDC(None, dc);
            if rows == h {
                let rgb = px
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|p| [p[2], p[1], p[0]])
                    .collect();
                out = RgbImage::from_raw(w as u32, h as u32, rgb);
            }
        }
        let _ = DeleteObject(bmp.into());
        out
    }
}
#[cfg(not(windows))]
pub fn shell_thumbnail(_: &Path, _: u32) -> Option<RgbImage> {
    None
}

/// True for memory cards, USB sticks and discs: drives that can be gone the next time.
#[cfg(windows)]
pub fn is_removable(path: &Path) -> bool {
    use std::path::{Component, Prefix};
    use windows::{Win32::Storage::FileSystem::GetDriveTypeW, core::HSTRING};
    let Some(Component::Prefix(p)) = path.components().next() else {
        return false;
    };
    let (Prefix::Disk(d) | Prefix::VerbatimDisk(d)) = p.kind() else {
        return false;
    };
    // 2 is a removable drive and 5 is a disc.
    // SAFETY: the call reads a string that lives until it returns.
    let kind = unsafe { GetDriveTypeW(&HSTRING::from(format!("{}:\\", d as char))) };
    matches!(kind, 2 | 5)
}
#[cfg(target_os = "macos")]
pub fn is_removable(path: &Path) -> bool {
    path.starts_with("/Volumes")
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn is_removable(path: &Path) -> bool {
    path.starts_with("/media") || path.starts_with("/run/media")
}

#[cfg(all(test, windows))]
mod tests {
    #[test]
    fn the_windows_drive_is_not_removable() {
        let d = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap());
        assert!(!super::is_removable(&d));
        assert!(!super::is_removable(std::path::Path::new("no/drive")));
    }
}
