# Tone

A fast photo library and RAW editor for Windows, macOS and Linux. Sort, edit and export your photos on your own computer. Tone has no account and no network code, and it never changes your original files.

![Editing a photo in Tone](docs/images/edit.png)

- **Library:** projects, linked folders, stars, flags, colour labels, side-by-side compare.
- **Edit:** light, colour, tone curve, colour mixer, colour grading, sharpening, noise reduction, lens corrections.
- **Tools:** crop and auto straighten, heal and object removal, masks that you can stack.
- **History:** every photo keeps its steps. Branch into versions, compare them and export each one.
- **Many photos at once:** copy the edits of one photo to others, use presets, export in bulk.
- **Files:** RAW (such as CR3, CR2, NEF, ARW, RAF, DNG), JPEG, PNG, TIFF and WebP. Exports JPEG, PNG, TIFF and WebP.

## Screenshots

| Library | Masks |
| --- | --- |
| ![Library with projects on the left](docs/images/library.png) | ![A round mask on the sun, shown in red](docs/images/masks.png) |
| **Crop and straighten** | **Light mode** |
| ![Crop with guides and straighten buttons](docs/images/crop.png) | ![The library in light mode](docs/images/light.png) |

The pictures in these screenshots are drawn by a program.

## Install

Get the file for your system from [Releases](https://github.com/AidanInceer/tone/releases). If there is no release yet, see [Build it yourself](#build-it-yourself).

| System | File | Needs |
| --- | --- | --- |
| Windows | `Tone-windows-x64.zip` | Windows 10 or 11, 64-bit |
| macOS | `Tone-macos.zip` | macOS 11 or later, Apple or Intel chip |
| Linux | `Tone-linux-x64.tar.gz` | 64-bit Intel or AMD, glibc 2.35 or later (such as Ubuntu 22.04), a graphics driver with Vulkan |

Tone is made and used on Windows. The macOS and Linux versions pass the same automated tests, but have had little use by hand. Please [report problems](https://github.com/AidanInceer/tone/issues).

### Windows

1. Right-click the zip and choose **Extract All**.
2. Move the `Tone` folder to a place where it can stay, such as your user folder.
3. Start `Tone.exe`. To keep it close, right-click its taskbar icon and choose **Pin to taskbar**.

Tone is not signed, so Windows can show "Windows protected your PC". Choose **More info**, then **Run anyway**.

### macOS

1. Double-click the zip and drag `Tone.app` to **Applications**.
2. Open Tone. macOS blocks it the first time, because Tone is not signed with an Apple account.
3. Open **System Settings**, **Privacy & Security**, scroll down and choose **Open Anyway**.

### Linux

```sh
tar -xzf Tone-linux-x64.tar.gz
cd Tone
./install.sh
```

This adds Tone to your app menu, for your user only. You can also run `./tone` without installing it. If Tone does not start, install the Vulkan driver, for example `sudo apt install mesa-vulkan-drivers`.

### Update or remove

To update, replace the program with the new one. Your library and edits stay. Tone does not look for updates itself.

To remove Tone, delete the program. To also remove your library and edits, delete the folders under [Where your files are](#where-your-files-are).

## First steps

1. **Add photos.** Choose **Add photos**, or drop files on the window. For a folder, **Link the folder** leaves the photos where they are, and new files appear by themselves. **Copy into Tone** makes copies in the Tone folder. That is best for memory cards.
2. **Sort.** Use the arrow keys to move, `1` to `5` for stars, `A` to pick and `S` to reject.
3. **Edit.** Press `Enter` to open a photo. Drag the sliders on the right, and double-click a slider to reset it. The buttons at the top right open Crop, Heal and Mask.
4. **Try another version.** Click an earlier step in **History** and change something. Tone keeps both, under **Versions**.
5. **Use the same edits on other photos.** Copy with `Ctrl+C`, select the photos in the library, and paste with `Ctrl+V`.
6. **Export.** Press `Ctrl+E`, then choose the format, size and folder.

## Shortcuts

On a Mac, use `Cmd` for `Ctrl` and `Option` for `Alt`. Press `?` in Tone for the full list.

| Keys | What they do |
| --- | --- |
| `G`, `Enter` | Library, Edit |
| `Z` `X` `C` `V` `B` | Cascade, by day, folders, compare, one photo |
| `1` to `5`, `0` | Stars, no stars |
| `A` `S` `D` | Pick, reject, clear |
| `Q` `W` `E` `R` | Adjust, Crop, Heal, Mask |
| `.` | Show the original |
| `M`, `F`, `Tab` | Fit or 100%, full screen, side panels |
| `Ctrl+Z`, `Ctrl+Shift+Z` | Undo, redo |
| `Ctrl+C`, `Ctrl+V` | Copy edits, paste edits |
| `Ctrl+Shift+V` | Choose what to paste |
| `Ctrl+I`, `Ctrl+E` | Add photos, export |

## Where your files are

| | Windows | macOS | Linux |
| --- | --- | --- | --- |
| Library | `%LOCALAPPDATA%\PhotoEditor` | `~/Library/Application Support/Tone` | `~/.local/share/tone` |
| Copied photos | `%USERPROFILE%\Tone` | `~/Tone` | `~/Tone` |
| Edit files | `%USERPROFILE%\Tone\_Edits` | `~/Tone/_Edits` | `~/Tone/_Edits` |

- **Library:** `library.db` holds all projects, edits and stars. Tone copies it to `backups` before a new version opens it, and keeps the 10 newest copies.
- **Edit files:** a small JSON file for each photo that you edited or rated, with all steps and versions. If you add the photo again, also on another computer, its edits come back. Settings can change the folder.
- **Linked folders:** Tone only reads them. On Windows, OneDrive files that are online-only download when you open or export them.
- Removing a project or a photo from Tone never deletes the photo file.

## Object removal with AI (optional)

Tone removes objects with matching texture from the same photo. It can also use a small AI model on your computer. The model is not included. Put these files in a `models` folder in the library folder above, or next to the program:

- `models/migan.onnx`: [MI-GAN 512](https://huggingface.co/andraniksargsyan/migan), 29.5 MB, MIT, Picsart AI Research. SHA-256 `593eba0b7e04730f1b61c0a3cbca68d97d8d6a7ff5c6a44a7b9d7fcd880fc5ae`.
- `models/runtime/`: the library file from [ONNX Runtime 1.22](https://github.com/microsoft/onnxruntime/releases/tag/v1.22.1), MIT, Microsoft. Name it `onnxruntime.dll` on Windows, `libonnxruntime.dylib` on macOS and `libonnxruntime.so` on Linux.

This is tested on Windows only. Tone switches off the telemetry of ONNX Runtime.

## Build it yourself

1. Install [Rust](https://rustup.rs) and the tools for your system:
   - **Windows:** the Visual Studio C++ build tools. The Rust installer offers them.
   - **macOS:** `xcode-select --install`
   - **Linux (Ubuntu, Debian):** `sudo apt install build-essential mesa-vulkan-drivers libxkbcommon-x11-0`
2. Get the code and build it:

```sh
git clone https://github.com/AidanInceer/tone
cd tone
cargo build --release -p photo-app
```

3. The program is `target/release/photo-app` (`photo-app.exe` on Windows). Start it from there, or give it another name and move it.

On Windows, `.\tools\update.ps1` tests, builds and puts the new version at `Tone.exe`. It also works while Tone is open: Tone then shows "Relaunch to update".

GitHub tests and builds every change on all three systems (`.github/workflows/build.yml`). A tag such as `v0.1.0` also makes a draft release with the downloads.

## How the code is organised

| Crate | Job |
| --- | --- |
| `core` | Edit parameters, branching history, curves, crop geometry. No files, GPU or UI. |
| `decode` | Reads RAW, JPEG, PNG, TIFF and WebP. Hides the RAW library. |
| `render` | The GPU edit pipeline (`edit.wgsl`). |
| `catalog` | The library database, import, projects and linked folders. |
| `fill` | Removes objects: finds matching texture in the same photo, or uses the model in `ai`. |
| `ai` | Runs the object removal model on this PC. |
| `lens` | Lens profiles, and measuring of colour fringes. |
| `export` | Full-size export. |
| `app` | Window, screens, tools and shortcuts. `system.rs` holds what differs between Windows, macOS and Linux. |

To add an adjustment: add one line to the table in `core/src/params.rs`, use `P_<key>` in `render/src/edit.wgsl`, and add a row in `app/src/panels.rs`. History, copy and paste, presets and saving then work without more code. `geo()` in the shader and `to_source()` in `core/src/geometry.rs` must stay the same.

## Checks

- `cargo test --workspace`
- `cargo run --release -p photo-decode --example bench -- <raw files>` times RAW decoding.
- `cargo run --release -p photo-render --example sheet -- out.jpg <raw files>` compares renders with the camera JPEG.
- Feature `shots` drives the app with a script and saves screenshots (`app/src/shots.rs`). `PHOTO_TOUR=1` uses drawn photos and runs on GitHub too.
- `cargo run --release -p photo-catalog --example link -- <folder>` links a folder in a temporary library and checks that nothing downloads.
- `cargo run --release -p photo-lens --example check -- <raw files>` compares colour fringes in photos with the lens profiles.
- `cargo run --release -p photo-lens --example straight -- <out.png> <raw files>` shows what Straighten and Upright do.

## Lens data

Lens profiles come from the [Lensfun](https://lensfun.github.io) project through the `lensfun` crate (LGPL-3.0). The lens data is CC BY-SA 3.0, by the Lensfun contributors.

Database triggers list the edit files that are out of date, so no change is missed after a crash (`catalog/src/sidecar.rs`). `crates/app/icon.py` draws the logo files in `design/logo`.
