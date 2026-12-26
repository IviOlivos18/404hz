//! 404 Hz de escritorio.
mod app;
mod dsp;
mod library;
mod midi;
mod mixer;
mod output;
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

pub fn run_desktop() -> eframe::Result {
    let id = "404hz-nativa";
    let viewport = egui::ViewportBuilder::default()
        .with_title("404 Hz")
        .with_inner_size([1280.0, 800.0])
        .with_min_inner_size([760.0, 480.0])
        .with_maximized(true);
    let options = eframe::NativeOptions {
        viewport: viewport.with_app_id(id),
        ..Default::default()
    };
    eframe::run_native(id, options, Box::new(move |cc| {
        configure_fonts(&cc.egui_ctx);
        Ok(Box::new(app::App::new(cc.egui_ctx.clone())))
    }))
}
