//! Entradas de escritorio y Android para el mismo motor de audio.
#![recursion_limit = "256"]
#[cfg(not(target_os = "android"))]
mod app;
#[cfg(target_os = "android")]
mod android;
mod dsp;
#[cfg(not(target_os = "android"))]
mod drives;
#[cfg(not(target_os = "android"))]
mod film;
#[cfg(not(target_os = "android"))]
mod guard;
mod library;
#[cfg(not(target_os = "android"))]
mod midi;
mod mixer;
mod mobile;
mod output;
#[cfg(not(target_os = "android"))]
mod screen;
mod widgets;
mod youtube;

use eframe::egui;

fn configure_fonts(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        ("normal", &include_bytes!("../assets/JetBrainsMono-Regular.ttf")[..]),
        ("negrita", &include_bytes!("../assets/JetBrainsMono-Bold.ttf")[..]),
    ] {
        fonts.font_data.insert(
            name.into(),
            std::sync::Arc::new(egui::FontData::from_static(bytes)),
        );
    }
    let fallback = fonts.families[&egui::FontFamily::Proportional].clone();
    for (family, name) in [
        (egui::FontFamily::Proportional, "normal"),
        (egui::FontFamily::Monospace, "normal"),
        (egui::FontFamily::Name("negrita".into()), "negrita"),
    ] {
        let mut chain = vec![name.to_owned()];
        chain.extend(fallback.clone());
        fonts.families.insert(family, chain);
    }
    ctx.set_fonts(fonts);
}

#[cfg(not(target_os = "android"))]
pub fn run_desktop() -> eframe::Result {
    let preview = std::env::args().any(|arg| arg == "--mobile");
    let (id, viewport) = if preview {
        (
            "404hz-movil-preview",
            egui::ViewportBuilder::default()
                .with_title("404 Hz móvil")
                .with_inner_size([410.0, 800.0])
                .with_min_inner_size([300.0, 380.0]),
        )
    } else {
        (
            "404hz-nativa",
            egui::ViewportBuilder::default()
                .with_title("404 Hz")
                .with_inner_size([1280.0, 800.0])
                .with_min_inner_size([760.0, 480.0])
                .with_maximized(true),
        )
    };
    let options = eframe::NativeOptions {
        viewport: viewport.with_app_id(id),
        ..Default::default()
    };
    guard::watch();
    eframe::run_native(id, options, Box::new(move |cc| {
        configure_fonts(&cc.egui_ctx);
        if preview {
            let root = dirs::data_dir().unwrap_or_default().join(id);
            Ok(Box::new(mobile::Mobile::new(&cc.egui_ctx, root)))
        } else {
            Ok(Box::new(app::App::new(cc.egui_ctx.clone())))
        }
    }))
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(activity: winit::platform::android::activity::AndroidApp) {
    let Some(root) = activity.internal_data_path() else {
        eprintln!("404 Hz: no se pudo abrir el almacenamiento privado");
        return;
    };
    let options = eframe::NativeOptions {
        android_app: Some(activity.clone()),
        ..Default::default()
    };
    let result = eframe::run_native("404 Hz", options, Box::new(move |cc| {
        configure_fonts(&cc.egui_ctx);
        Ok(Box::new(mobile::Mobile::new(&cc.egui_ctx, root, android::Android(activity.clone()))))
    }));
    if let Err(error) = result {
        eprintln!("404 Hz: {error}");
    }
}
