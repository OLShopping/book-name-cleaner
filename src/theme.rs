use eframe::egui;

pub const WINDOW_BG: egui::Color32 = egui::Color32::from_rgb(255, 255, 255);
pub const BAR: egui::Color32 = egui::Color32::from_rgb(238, 243, 250);
pub const HEAD: egui::Color32 = egui::Color32::from_rgb(246, 249, 253);
pub const HOVER: egui::Color32 = egui::Color32::from_rgb(240, 246, 255);
pub const BORDER: egui::Color32 = egui::Color32::from_rgb(216, 225, 238);
pub const DIVIDER: egui::Color32 = egui::Color32::from_rgb(186, 202, 224);
pub const INPUT_BORDER: egui::Color32 = egui::Color32::from_rgb(185, 200, 222);
pub const TITLE: egui::Color32 = egui::Color32::from_rgb(22, 50, 92);
pub const TEXT: egui::Color32 = egui::Color32::from_rgb(31, 41, 55);
pub const MUTED: egui::Color32 = egui::Color32::from_rgb(100, 116, 139);
pub const DIM: egui::Color32 = egui::Color32::from_rgb(148, 163, 184);
pub const ACCENT: egui::Color32 = egui::Color32::from_rgb(29, 111, 226);
pub const ACCENT_SOFT: egui::Color32 = egui::Color32::from_rgb(231, 240, 255);
pub const OK: egui::Color32 = egui::Color32::from_rgb(15, 138, 95);
pub const WARN: egui::Color32 = egui::Color32::from_rgb(217, 119, 6);
pub const ERROR: egui::Color32 = egui::Color32::from_rgb(220, 38, 38);

/// 预览行底色：无需修改（绿）与待改名（蓝）
pub const ROW_UNCHANGED_BG: egui::Color32 = egui::Color32::from_rgb(201, 236, 216);
pub const ROW_UNCHANGED_BAR: egui::Color32 = egui::Color32::from_rgb(21, 128, 61);
pub const ROW_UNCHANGED_HOVER: egui::Color32 = egui::Color32::from_rgb(180, 226, 201);
pub const ROW_RENAME_BG: egui::Color32 = egui::Color32::from_rgb(201, 222, 255);
pub const ROW_RENAME_BAR: egui::Color32 = egui::Color32::from_rgb(21, 88, 192);
pub const ROW_RENAME_HOVER: egui::Color32 = egui::Color32::from_rgb(180, 208, 255);
/// 冲突优先级最高，用红色压过「待改名」底色
pub const ROW_CONFLICT_BG: egui::Color32 = egui::Color32::from_rgb(254, 202, 202);
pub const ROW_CONFLICT_BAR: egui::Color32 = egui::Color32::from_rgb(185, 28, 28);
pub const ROW_CONFLICT_HOVER: egui::Color32 = egui::Color32::from_rgb(252, 165, 165);
/// 清理后为空：琥珀
pub const ROW_EMPTY_BG: egui::Color32 = egui::Color32::from_rgb(253, 230, 190);
pub const ROW_EMPTY_BAR: egui::Color32 = egui::Color32::from_rgb(194, 65, 12);
pub const ROW_EMPTY_HOVER: egui::Color32 = egui::Color32::from_rgb(251, 216, 158);

/// 按文件状态返回（行底色、左侧色条、悬停底色）
pub fn row_colors(status: crate::engine::ItemStatus) -> (egui::Color32, egui::Color32, egui::Color32) {
    match status {
        crate::engine::ItemStatus::Unchanged => (
            ROW_UNCHANGED_BG,
            ROW_UNCHANGED_BAR,
            ROW_UNCHANGED_HOVER,
        ),
        crate::engine::ItemStatus::EmptyResult => {
            (ROW_EMPTY_BG, ROW_EMPTY_BAR, ROW_EMPTY_HOVER)
        }
        crate::engine::ItemStatus::Conflict => {
            (ROW_CONFLICT_BG, ROW_CONFLICT_BAR, ROW_CONFLICT_HOVER)
        }
        crate::engine::ItemStatus::ToRename => {
            (ROW_RENAME_BG, ROW_RENAME_BAR, ROW_RENAME_HOVER)
        }
    }
}

pub fn apply(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::light();
    visuals.panel_fill = WINDOW_BG;
    visuals.window_fill = WINDOW_BG;
    visuals.extreme_bg_color = HEAD;
    visuals.override_text_color = Some(TEXT);
    visuals.weak_text_color = Some(MUTED);
    visuals.warn_fg_color = WARN;
    visuals.error_fg_color = ERROR;
    visuals.hyperlink_color = ACCENT;
    visuals.selection.bg_fill = ACCENT_SOFT;
    visuals.selection.stroke = egui::Stroke::new(1.0, ACCENT);

    let setup = |w: &mut egui::style::WidgetVisuals, bg: egui::Color32, weak: egui::Color32,
                     stroke: egui::Color32, fg: egui::Color32| {
        w.bg_fill = bg;
        w.weak_bg_fill = weak;
        w.bg_stroke = egui::Stroke::new(1.0, stroke);
        w.fg_stroke = egui::Stroke::new(1.0, fg);
        w.corner_radius = egui::CornerRadius::same(4);
    };
    setup(
        &mut visuals.widgets.noninteractive,
        WINDOW_BG,
        WINDOW_BG,
        BORDER,
        MUTED,
    );
    setup(
        &mut visuals.widgets.inactive,
        WINDOW_BG,
        WINDOW_BG,
        INPUT_BORDER,
        TEXT,
    );
    setup(&mut visuals.widgets.hovered, HOVER, HOVER, ACCENT, TEXT);
    setup(
        &mut visuals.widgets.active,
        ACCENT_SOFT,
        ACCENT_SOFT,
        ACCENT,
        TEXT,
    );
    // egui 0.38 的 theme() 在初始化阶段可能回退到 Dark，而实际渲染用 Light；
    // 两套主题都写入同一套视觉样式与 spacing/text_styles，确保一定生效。
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
        ctx.set_visuals_of(theme, visuals.clone());
    }
    for theme in [egui::Theme::Light, egui::Theme::Dark] {
    ctx.style_mut_of(theme, |style| {
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(11.0, 5.0);
        // 让滚动条常驻且清晰可辨：floating 模式 + 常驻分配宽度 + 全不透明
        style.spacing.scroll = egui::style::ScrollStyle {
            floating: true,
            bar_width: 10.0,
            handle_min_length: 36.0,
            bar_inner_margin: 2.0,
            bar_outer_margin: 2.0,
            floating_width: 6.0,
            floating_allocated_width: 8.0,
            foreground_color: true,
            dormant_background_opacity: 1.0,
            dormant_handle_opacity: 1.0,
            active_background_opacity: 1.0,
            active_handle_opacity: 1.0,
            interact_background_opacity: 0.8,
            interact_handle_opacity: 0.8,
            ..Default::default()
        };
        let proportional = egui::FontFamily::Proportional;
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::new(12.0, proportional.clone()));
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::new(14.0, proportional.clone()));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::new(14.0, proportional.clone()));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::new(19.0, proportional));
    });
    }
}

pub fn primary_btn(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(text)
        .fill(ACCENT)
        .stroke(egui::Stroke::new(1.0, ACCENT))
        .corner_radius(egui::CornerRadius::same(4))
}

pub fn secondary_btn(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(text)
        .fill(WINDOW_BG)
        .stroke(egui::Stroke::new(1.0, INPUT_BORDER))
        .corner_radius(egui::CornerRadius::same(4))
}

/// 底部主操作按钮（更大，便于点击）
pub fn large_primary_btn(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    primary_btn(text).min_size(egui::vec2(132.0, 36.0))
}

pub fn large_secondary_btn(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    secondary_btn(text).min_size(egui::vec2(116.0, 36.0))
}

pub fn tiny_btn(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    egui::Button::new(text)
        .fill(WINDOW_BG)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(4))
}

pub fn card(fill: egui::Color32) -> egui::Frame {
    egui::Frame::default()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, BORDER))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(egui::Margin {
            left: 14,
            right: 14,
            top: 10,
            bottom: 10,
        })
}

/// 在卡片内绘制铺满宽度的顶部/底部条，返回其内容结果
pub fn full_bar<R>(
    ui: &mut egui::Ui,
    fill: egui::Color32,
    height: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    full_bar_with_rect(ui, fill, height, |ui, _bar| {
        ui.add_space(12.0);
        add_contents(ui)
    })
}

/// 同 full_bar，同时把整条区域矩形传给内容，便于绘制对齐的分隔线
pub fn full_bar_with_rect<R>(
    ui: &mut egui::Ui,
    fill: egui::Color32,
    height: f32,
    add_contents: impl FnOnce(&mut egui::Ui, egui::Rect) -> R,
) -> R {
    let rect = ui.available_rect_before_wrap();
    let bar = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), height));
    ui.painter().rect_filled(bar, 0.0, fill);
    ui.allocate_ui_with_layout(
        bar.size(),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| add_contents(ui, bar),
    )
    .inner
}

pub fn badge(ui: &mut egui::Ui, text: &str, fg: egui::Color32, bg: egui::Color32) {
    egui::Frame::default()
        .fill(bg)
        .corner_radius(egui::CornerRadius::same(3))
        .inner_margin(egui::Margin {
            left: 7,
            right: 7,
            top: 2,
            bottom: 2,
        })
        .show(ui, |ui| {
            ui.colored_label(fg, egui::RichText::new(text).size(12.0));
        });
}

pub fn ext_color(ext: &str) -> egui::Color32 {
    match ext.to_ascii_lowercase().as_str() {
        "epub" => egui::Color32::from_rgb(47, 125, 225),
        "pdf" => egui::Color32::from_rgb(220, 75, 62),
        "zip" | "rar" | "7z" => egui::Color32::from_rgb(199, 139, 33),
        "mobi" | "azw3" => egui::Color32::from_rgb(108, 92, 231),
        _ => egui::Color32::from_rgb(83, 101, 125),
    }
}

pub fn ext_badge(ui: &mut egui::Ui, ext: &str) {
    let short = match ext.to_ascii_lowercase().as_str() {
        "epub" => "EB",
        "pdf" => "PDF",
        "zip" => "ZIP",
        "mobi" => "MB",
        "azw3" => "A3",
        "ps1" => "PS",
        _ => "FILE",
    };
    let bg = ext_color(ext);
    egui::Frame::default()
        .fill(bg)
        .corner_radius(egui::CornerRadius::same(3))
        .inner_margin(egui::Margin {
            left: 5,
            right: 5,
            top: 1,
            bottom: 1,
        })
        .show(ui, |ui| {
            ui.colored_label(
                egui::Color32::WHITE,
                egui::RichText::new(short).size(11.0).strong(),
            );
        });
}
