# Developing Tone

How to build Tone, how the code is organised, and how to add an AI model. To install and use Tone, see the [README](../README.md).

## Build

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
| `ai` | Runs the AI models on this PC: noise reduction and object removal. |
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

`PHOTO_LIBRARY` sets another library file, for tests. The edit files and the `models` folder then go next to it.

## Add an AI model

Each model needs code that prepares the photo and uses the result, so there is no general plugin system. To add one:

1. Add an entry to `ITEMS` in `crates/ai/src/models.rs`: links, size, licence, SHA-256 of the download, and its place in the `models` folder. The "AI models" window in Tone shows this list, and it accepts only files with these checksums.
2. Run the model in `crates/ai`. `noise.rs` works in tiles on the whole photo, and `lib.rs` (`Model::patch`) works on one area.
3. Call it from `Base` in `crates/fill/src/lib.rs` if it changes the photo before the adjustments.

A model must be optional, run offline, and have a licence that lets people use it for free. Tone never downloads a model itself.

`cargo run --release -p photo-ai --example noise -- <models folder> <graphics card number or cpu> <out.png> <raw> <x> <y> <width>` compares noise reduction models.

These models are candidates for the next tools:

| Use | Model | Size | Licence |
| --- | --- | --- | --- |
| Mask an object with a click | [MobileSAM](https://huggingface.co/Acly/MobileSAM) | 45 MB | MIT |
| Mask the subject | [BiRefNet lite](https://huggingface.co/onnx-community/BiRefNet_lite-ONNX) | 115 MB | MIT |
| Noise reduction for JPEG | [NAFNet](https://github.com/darktable-org/darktable-ai/releases) | 108 MB | MIT |
