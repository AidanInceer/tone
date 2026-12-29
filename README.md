# Tone

Logo files are in `design/logo`. `crates/app/icon.py` draws them.

A fast local photo library and RAW editor for Windows. It has no network code. Original photos are never changed.

## Run

Start `Tone.exe`. The library is one file: `%LOCALAPPDATA%\PhotoEditor\library.db`. Back it up to keep edits, stars and history. Press `?` in the app for all shortcuts.

## Where photos go

"Add photos" copies files to `%USERPROFILE%\Tone\<project name>`. The user can choose another folder. A project keeps its folder when its name changes. Removing a project never deletes photo files.

## Edit files

Tone writes one small JSON file for each photo with edits, stars, flags or labels: `%USERPROFILE%\Tone\_Edits\<project>\<photo>.<size>.json`. It holds all steps and versions, with the time of each step. Settings can change the folder. Tone never writes next to the photos.

The library is still the main store. The files are a second copy: when a photo is added or linked again, also in a new library, its edits come back. Database triggers keep a list of files that are out of date, so no change is missed after a crash (`catalog/src/sidecar.rs`).

## Linked folders

A linked folder shows up as a project. Tone only reads it: the files stay where they are. It checks for changes at the start, when the window gets the focus, and once a minute. OneDrive files that are online-only show the picture that OneDrive supplies, and download only when you open or export them.

## Build

Needs Rust and the Visual Studio C++ build tools.

```powershell
.\tools\update.ps1
```

This tests, builds and puts the new version at `Tone.exe`. The path never changes, so pins and shortcuts keep working. It also works while Tone is open: Tone then shows "Relaunch to update". Always use this script, because a plain copy fails while Tone is open.

The first time that a new build opens the library, Tone copies the library to the `backups` folder next to it. It keeps the 10 newest copies.

## Code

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
| `app` | Window, screens, tools and shortcuts. |

To add an adjustment: add one line to the table in `core/src/params.rs`, use `P_<key>` in `render/src/edit.wgsl`, and add a row in `app/src/panels.rs`. History, copy and paste, presets and saving then work without more code. `geo()` in the shader and `to_source()` in `core/src/geometry.rs` must stay the same.

## Checks

- `cargo test --workspace`
- `cargo run --release -p photo-decode --example bench -- <raw files>` times RAW decoding.
- `cargo run --release -p photo-render --example sheet -- out.jpg <raw files>` compares renders with the camera JPEG.
- Feature `shots` drives the app with a script and saves screenshots (`app/src/shots.rs`).
- `cargo run --release -p photo-catalog --example link -- <folder>` links a folder in a temporary library and checks that nothing downloads.
- `cargo run --release -p photo-lens --example check -- <raw files>` compares colour fringes in photos with the lens profiles.
- `cargo run --release -p photo-lens --example straight -- <out.png> <raw files>` shows what Straighten and Upright do.

## Lens data

Lens profiles come from the [Lensfun](https://lensfun.github.io) project through the `lensfun` crate (LGPL-3.0). The lens data is CC BY-SA 3.0, by the Lensfun contributors.

## Object removal model

`models/` holds the model and the program that runs it. It is not in git. Without these files, Tone uses only the fill from the photo.

- `models/migan.onnx`: MI-GAN 512, 29.5 MB, MIT, Picsart AI Research. From `huggingface.co/andraniksargsyan/migan`. SHA-256 `593eba0b7e04730f1b61c0a3cbca68d97d8d6a7ff5c6a44a7b9d7fcd880fc5ae`.
- `models/runtime/onnxruntime.dll`: ONNX Runtime 1.22.1, 12 MB, MIT, Microsoft. From the GitHub release `onnxruntime-win-x64-1.22.1.zip`. Its telemetry is switched off.
