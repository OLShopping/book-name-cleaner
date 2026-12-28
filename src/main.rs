// GUI 程序：不分配控制台窗口（双击运行不再出现黑色命令行窗口）
#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod config;
mod engine;
mod rules;
mod theme;
mod watcher;

use eframe::egui;
use std::sync::Arc;

/// 注入 Windows 中文字体，避免默认字体无法显示中文
fn setup_chinese_font(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    for path in [r"C:\Windows\Fonts\Deng.ttf", r"C:\Windows\Fonts\simhei.ttf"] {
        if let Ok(bytes) = std::fs::read(path) {
            let key = "cjk_system".to_owned();
            fonts
                .font_data
                .insert(key.clone(), Arc::new(egui::FontData::from_owned(bytes)));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, key.clone());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .insert(0, key);
            break;
        }
    }
    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result<()> {
    let title = format!("书籍文件名清理工具 v{}", env!("CARGO_PKG_VERSION"));
    // 窗口 / 任务栏图标（exe 文件图标由 build.rs 嵌入 PE 资源）
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/app.png"))
        .expect("窗口图标解码失败");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([900.0, 900.0])
            .with_min_inner_size([720.0, 900.0])
            .with_title(&title)
            .with_icon(icon),
        ..Default::default()
    };

    eframe::run_native(
        &title,
        options,
        Box::new(|cc| {
            setup_chinese_font(&cc.egui_ctx);
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(app::CleanerApp::new(cc.egui_ctx.clone())))
        }),
    )
}
