# 1. Tech stack

Status: accepted (2026-12-28)

## Decision

Rust, one native Windows executable, no web view.

| Part | Choice | Licence |
| --- | --- | --- |
| Window and UI | egui | MIT or Apache-2.0 |
| Edit pipeline and display | wgpu shaders, shared device with the UI | MIT or Apache-2.0 |
| RAW decode | rawler | LGPL-2.1 |
| Library and edit history | SQLite file | Public domain |

## Why

- The edited photo stays in GPU memory from edit to screen. A web view needs a copy out of the GPU process.
- No garbage collector and no browser processes, so memory limits can be set and measured.
- Rejected: Tauri and Electron (browser processes and memory), Slint (GPL or its own licence terms).

## Costs

- egui needs custom styling to match the mockup.
- rawler has no stable API. Keep it behind our own decoder interface so it can be replaced.
- LGPL-2.1 sets conditions if the app is given to other people as a closed binary. Review before any release.

## Planned modules

`core` (edit parameters, history graph), `decode`, `render`, `catalog`, `export`, `app` (UI only). No module except `app` depends on the UI.

## Measured

Ryzen 7 9800X3D, Radeon RX 9070 XT, Canon EOS 90D CR3 files (32 MP), 2026-12-28.

| Action | Result |
| --- | --- |
| Open a RAW at half size | 0.17 to 0.19 s |
| Decode a RAW at full size | 0.22 to 0.28 s |
| Draw one 4K frame with six edits | 1.3 ms |
| Import 1,000 RAW files in place | 2.5 s |
| Save a bulk edit on 1,000 photos | 8 ms |
| Private memory: library with 1,000 photos | 210 to 580 MB |
| Private memory: editing | 420 to 920 MB, peak 1.1 GB |

The 1,000 files were hard links to 5 photos, so the disk cache helped. Files from a memory card will be slower.
