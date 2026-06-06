mod sanitize;
mod translator;
mod pdf_processor;
mod word_processor;
mod worker;
mod gui;

use eframe::egui::{self, FontDefinitions, FontFamily, FontData};
use std::path::Path;

fn main() {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([800.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "文档批量翻译工具",
        options,
        Box::new(|cc| {
            // 加载中文字体
            let font_path = "C:/Windows/Fonts/simsun.ttc";
            if Path::new(font_path).exists() {
                let mut fonts = FontDefinitions::default();
                if let Ok(data) = std::fs::read(font_path) {
                    fonts.font_data.insert(
                        "SimSun".to_owned(),
                        FontData::from_owned(data).tweak(egui::FontTweak::default()),
                    );
                    fonts
                        .families
                        .entry(FontFamily::Proportional)
                        .or_default()
                        .insert(0, "SimSun".to_owned());
                    fonts
                        .families
                        .entry(FontFamily::Monospace)
                        .or_default()
                        .push("SimSun".to_owned());
                    cc.egui_ctx.set_fonts(fonts);
                }
            } else {
                let font_path = "C:/Windows/Fonts/msyh.ttc";
                if Path::new(font_path).exists() {
                    let mut fonts = FontDefinitions::default();
                    if let Ok(data) = std::fs::read(font_path) {
                        fonts.font_data.insert(
                            "Microsoft YaHei".to_owned(),
                            FontData::from_owned(data).tweak(egui::FontTweak::default()),
                        );
                        fonts
                            .families
                            .entry(FontFamily::Proportional)
                            .or_default()
                            .insert(0, "Microsoft YaHei".to_owned());
                        fonts
                            .families
                            .entry(FontFamily::Monospace)
                            .or_default()
                            .push("Microsoft YaHei".to_owned());
                        cc.egui_ctx.set_fonts(fonts);
                    }
                }
            }
            Box::new(gui::TranslatorApp::default())
        }),
    )
    .unwrap();
}
