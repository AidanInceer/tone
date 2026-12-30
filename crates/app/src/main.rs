#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! The desktop app. It holds the window and the state of the UI. All photo work is in the other crates.
mod add;
mod app;
mod bar;
mod chrome;
mod curve_view;
mod dialogs;
mod edit;
mod folders;
mod heal;
mod hist;
mod layout;
mod lens;
mod library;
mod marks;
mod outline;
mod panels;
mod projects;
mod settings;
#[cfg(feature = "shots")]
mod shots;
mod skins;
mod system;
mod theme;
mod update;
mod versions;
mod widgets;
mod work;

use eframe::{egui, egui_wgpu, wgpu};

fn main() -> eframe::Result {
    #[cfg(feature = "shots")]
    let _ = shots::BORN.set(std::time::Instant::now());
    if std::env::args().any(|a| a == "--check") {
        std::process::exit(if update::self_check() { 0 } else { 1 });
    }
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    // Looking at one graphics system is quicker than at all of them. `retry` covers the rest.
    let chosen = wgpu::Backends::from_env();
    let vulkan = std::env::var_os("WINDIR").is_some_and(|d| {
        std::path::Path::new(&d)
            .join("System32/vulkan-1.dll")
            .is_file()
    });
    let first = if vulkan {
        wgpu::Backends::VULKAN
    } else {
        wgpu::Backends::PRIMARY
    };
    setup.instance_descriptor.backends = chosen.unwrap_or(first);
    // Large photos need the GPU's own size limit, not the default of 8192.
    setup.device_descriptor = std::sync::Arc::new(|a| wgpu::DeviceDescriptor {
        label: Some("tone"),
        required_limits: a.limits(),
        // Small blocks: a photo gets memory of its own, which is free again as soon as the photo goes. In large
        // blocks, the small pictures between the photos would hold on to it.
        memory_hints: wgpu::MemoryHints::Manual {
            suballocated_device_memory_block_size: (8 << 20)..(16 << 20),
        },
        ..Default::default()
    });
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tone")
            // The top bar draws its own window buttons (chrome.rs). A Mac keeps its three round
            // buttons and its window edges, and Tone draws under them.
            .with_decorations(system::MAC)
            .with_fullsize_content_view(true)
            .with_title_shown(false)
            .with_titlebar_shown(false)
            .with_app_id("tone")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../icon.png"))
                    .expect("the icon is a valid PNG"),
            )
            .with_inner_size([1500.0, 940.0])
            .with_min_inner_size([980.0, 620.0]),
        wgpu_options: egui_wgpu::WgpuConfiguration {
            wgpu_setup: setup.into(),
            on_surface_status: std::sync::Arc::new(|s| match s {
                wgpu::CurrentSurfaceTexture::Lost => egui_wgpu::SurfaceErrorAction::RecreateSurface,
                // Also after a setup of the window that failed. See `on_uncaptured_error` in app.rs.
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Validation => {
                    egui_wgpu::SurfaceErrorAction::Reconfigure
                }
                _ => egui_wgpu::SurfaceErrorAction::SkipFrame,
            }),
            ..Default::default()
        },
        ..Default::default()
    };
    let run = eframe::run_native(
        "Tone",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)?))),
    );
    if run.is_err() && chosen.is_none() && vulkan {
        // This PC has Vulkan files but no graphics card for them. Start again with all systems.
        let again = std::env::current_exe().map(|e| {
            std::process::Command::new(e)
                .env("WGPU_BACKEND", "dx12,vulkan")
                .spawn()
        });
        if matches!(again, Ok(Ok(_))) {
            return Ok(());
        }
    }
    run
}
