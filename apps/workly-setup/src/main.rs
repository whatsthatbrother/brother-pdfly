//! Brother Workly Office Setup: one window in three steps (choose the apps, install them, launch them), in the
//! suite's warm paper look. The work itself is [`install`]: each app's own Windows Installer package, run in the
//! background.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod install;
mod text;
mod ui;

fn main() -> eframe::Result {
    let preview = std::env::args().any(|a| a == "--preview");
    let icon = image::load_from_memory(include_bytes!("../../../assets/brand/workly-mark-256.png"))
        .map(|img| {
            let rgba = img.to_rgba8();
            egui::IconData { width: rgba.width(), height: rgba.height(), rgba: rgba.into_raw() }
        })
        .ok();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(pdfcraft_brand::SUITE.to_owned() + " Setup")
        .with_inner_size([920.0, 640.0])
        .with_min_inner_size([760.0, 600.0])
        .with_decorations(false)
        .with_transparent(false);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }
    let run = |renderer| {
        let mut options = eframe::NativeOptions { viewport: viewport.clone(), renderer, ..Default::default() };
        if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_options.wgpu_setup
            && cfg!(windows)
        {
            setup.instance_descriptor.backends = eframe::wgpu::Backends::DX12;
        }
        eframe::run_native("brother-workly-setup", options, Box::new(move |cc| {
            read_texels_without_a_gpu(cc);
            Ok(Box::new(ui::Setup::new(&cc.egui_ctx, preview)))
        }))
    };
    let shown = run(eframe::Renderer::Wgpu).or_else(|_| run(eframe::Renderer::Glow));
    if let Err(error) = &shown {
        // Without a window the program would end with nothing on screen.
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title(format!("{} Setup", pdfcraft_brand::SUITE))
            .set_description(format!("Setup could not open its window: {error}\n\nInstall the app's .msi package instead."))
            .show();
    }
    shown
}

/// Where the processor draws, Windows' software renderer takes some 70 ms on an AMD processor to sample a texture over
/// one window, and egui samples one for every pixel it fills. Reading the texels in the shader gives the same picture
/// in an eighth of that. A graphics card keeps its own sampler.
fn read_texels_without_a_gpu(cc: &eframe::CreationContext<'_>) {
    use eframe::egui_wgpu::{Renderer, RendererOptions};
    let Some(state) = &cc.wgpu_render_state else { return };
    if state.adapter.get_info().device_type == eframe::wgpu::DeviceType::Cpu {
        let options = RendererOptions { predictable_texture_filtering: true, ..Default::default() };
        *state.renderer.write() = Renderer::new(&state.device, state.target_format, options);
    }
}
