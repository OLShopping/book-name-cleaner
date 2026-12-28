use crate::config;
use crate::engine::{self, ItemStatus, PlanItem, Resolution, UndoRecord};
use crate::rules::{RuleKind, Rules};
use crate::theme;
use crate::watcher::{DirPoll, DirWatcher};
use eframe::egui;
use eframe::egui::Widget;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// 文件预览列表固定显示 10 行（实测行距 26px）
const PREVIEW_LIST_HEIGHT: f32 = 260.0;
/// 规则列表固定显示 6 行（每行约 24px + 行间距 6px）
const RULES_LIST_HEIGHT: f32 = 180.0;
/// 手工输入路径后触发自动扫描的静止等待时间
const PATH_DEBOUNCE: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExtChoice {
    All,
    Epub,
    Pdf,
    Mobi,
    Azw3,
    Txt,
    Djvu,
    Fb2,
    Custom,
}

impl ExtChoice {
    fn label(self) -> &'static str {
        match self {
            ExtChoice::All => "全部文件",
            ExtChoice::Epub => "仅 .epub",
            ExtChoice::Pdf => "仅 .pdf",
            ExtChoice::Mobi => "仅 .mobi",
            ExtChoice::Azw3 => "仅 .azw3",
            ExtChoice::Txt => "仅 .txt",
            ExtChoice::Djvu => "仅 .djvu",
            ExtChoice::Fb2 => "仅 .fb2",
            ExtChoice::Custom => "自定义扩展名…",
        }
    }

    fn preset(self) -> Option<&'static str> {
        match self {
            ExtChoice::Epub => Some("epub"),
            ExtChoice::Pdf => Some("pdf"),
            ExtChoice::Mobi => Some("mobi"),
            ExtChoice::Azw3 => Some("azw3"),
            ExtChoice::Txt => Some("txt"),
            ExtChoice::Djvu => Some("djvu"),
            ExtChoice::Fb2 => Some("fb2"),
            _ => None,
        }
    }
}

pub struct CleanerApp {
    dir_input: String,
    rules: Rules,
    items: Vec<PlanItem>,
    selected: Vec<bool>,
    status_msg: String,
    status_is_error: bool,
    new_rule_text: String,
    new_rule_kind: RuleKind,
    rule_msg: String,
    show_conflict_dialog: bool,
    custom_name: String,
    apply_to_all: bool,
    undo_available: bool,
    ext_choice: ExtChoice,
    custom_ext_input: String,
    show_help: bool,
    rules_open: bool,
    initial_sized: bool,
    watcher: DirWatcher,
    last_signature: Vec<String>,
    path_edit_at: Option<Instant>,
}

impl CleanerApp {
    pub fn new(ctx: egui::Context) -> Self {
        Self {
            dir_input: String::new(),
            rules: config::load_rules(),
            items: Vec::new(),
            selected: Vec::new(),
            status_msg: "请选择文件夹，选定后自动扫描".to_string(),
            status_is_error: false,
            new_rule_text: String::new(),
            new_rule_kind: RuleKind::Phrase,
            rule_msg: String::new(),
            show_conflict_dialog: false,
            custom_name: String::new(),
            apply_to_all: false,
            undo_available: config::load_undo().is_some(),
            ext_choice: ExtChoice::All,
            custom_ext_input: String::new(),
            show_help: false,
            rules_open: true,
            initial_sized: false,
            watcher: DirWatcher::new(ctx),
            last_signature: Vec::new(),
            path_edit_at: None,
        }
    }

    /// 按当前字体实测最长规则行宽度计算窗口宽度；高度固定 900px
    fn desired_window_size(&self, ctx: &egui::Context) -> egui::Vec2 {
        let font_id = egui::FontId::new(14.0, egui::FontFamily::Proportional);
        let longest_rule = self
            .rules
            .items
            .iter()
            .map(|r| {
                ctx.fonts_mut(|fonts| {
                    fonts
                        .layout_no_wrap(r.text.clone(), font_id.clone(), theme::TEXT)
                        .size()
                        .x
                })
            })
            .fold(0.0_f32, f32::max);

        // 勾选框 + 间距 + 类型徽章 + 删除按钮 + 窗口内边距 + 右侧滚动条留白
        let width = (longest_rule + 220.0).clamp(780.0, 1500.0);
        egui::vec2(width, 900.0)
    }

    fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_msg = msg.into();
        self.status_is_error = is_error;
    }

    /// 当前允许处理的扩展名列表；空列表表示不限制
    fn allowed_exts(&self) -> Vec<String> {
        match self.ext_choice {
            ExtChoice::All => Vec::new(),
            ExtChoice::Custom => engine::parse_ext_list(&self.custom_ext_input),
            other => other.preset().map(|s| vec![s.to_string()]).unwrap_or_default(),
        }
    }

    fn visible_indices(&self) -> Vec<usize> {
        let allowed = self.allowed_exts();
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| engine::ext_matches(&item.old_name, &allowed))
            .map(|(i, _)| i)
            .collect()
    }

    /// 实际参与改名的文件：扩展名匹配且已勾选
    fn active_indices(&self) -> Vec<usize> {
        let allowed = self.allowed_exts();
        self.items
            .iter()
            .enumerate()
            .filter(|(i, item)| {
                engine::ext_matches(&item.old_name, &allowed)
                    && self.selected.get(*i).copied().unwrap_or(false)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// 完整扫描（手动点击「扫描」、切换文件夹、规则变动时调用）
    fn scan(&mut self) {
        self.path_edit_at = None;
        let dir = std::path::PathBuf::from(self.dir_input.trim());
        if !dir.is_dir() {
            self.watcher.stop();
            self.set_status("所选路径不是有效文件夹", true);
            return;
        }
        match engine::build_plan(&dir, &self.rules) {
            Ok(items) => {
                let total = items.len();
                let changed = items
                    .iter()
                    .filter(|i| matches!(i.status, ItemStatus::ToRename | ItemStatus::Conflict))
                    .count();
                let conflicts = items
                    .iter()
                    .filter(|i| i.status == ItemStatus::Conflict)
                    .count();
                self.last_signature = items.iter().map(|i| i.old_name.clone()).collect();
                self.selected = vec![true; total];
                self.items = items;
                self.watcher.ensure(&dir);
                self.set_status(
                    format!("扫描完成：共 {total} 个文件，拟改名 {changed} 个，冲突 {conflicts} 个"),
                    false,
                );
            }
            Err(e) => {
                self.watcher.stop();
                self.set_status(e, true);
            }
        }
    }

    /// 目录变化后的增量刷新：仅对新增文件名运行规则，按文件名保留勾选与冲突处理方案
    fn refresh_auto(&mut self) {
        let dir = std::path::PathBuf::from(self.dir_input.trim());
        if !dir.is_dir() {
            self.watcher.stop();
            return;
        }
        let Ok(snapshot) = engine::snapshot_names(&dir) else {
            self.watcher.stop();
            self.set_status("目标文件夹无法读取，请重新选择文件夹", true);
            return;
        };
        if snapshot == self.last_signature {
            return;
        }

        let mut old_map: HashMap<String, (PlanItem, bool)> = self
            .items
            .drain(..)
            .zip(self.selected.drain(..))
            .map(|(item, sel)| (item.old_name.clone(), (item, sel)))
            .collect();
        let old_resolutions: HashMap<String, Option<Resolution>> = old_map
            .iter()
            .map(|(name, (item, _))| (name.clone(), item.resolution.clone()))
            .collect();

        let mut new_items = Vec::with_capacity(snapshot.len());
        let mut new_selected = Vec::with_capacity(snapshot.len());
        let mut added = 0usize;
        for name in &snapshot {
            if let Some((item, sel)) = old_map.remove(name) {
                new_items.push(item);
                new_selected.push(sel);
            } else {
                new_items.push(engine::plan_item_for_name(name, &self.rules));
                new_selected.push(true);
                added += 1;
            }
        }
        let removed = old_map.len();

        engine::resolve_conflicts(&mut new_items);
        for item in &mut new_items {
            if item.status == ItemStatus::Conflict {
                item.resolution = old_resolutions
                    .get(&item.old_name)
                    .cloned()
                    .flatten();
            }
        }
        self.items = new_items;
        self.selected = new_selected;
        self.last_signature = snapshot;
        if !self.status_is_error {
            self.set_status(
                format!("目录已自动更新：新增 {added} 个、移除 {removed} 个文件"),
                false,
            );
        }
    }

    /// 每帧检查路径输入防抖与目录变化事件
    fn tick_auto(&mut self, ctx: &egui::Context) {
        if let Some(edit_at) = self.path_edit_at {
            let elapsed = edit_at.elapsed();
            if elapsed >= PATH_DEBOUNCE {
                self.scan();
            } else {
                ctx.request_repaint_after(PATH_DEBOUNCE - elapsed);
            }
        }
        // 冲突对话框打开期间暂停自动刷新，避免行索引变化
        if self.show_conflict_dialog {
            return;
        }
        match self.watcher.poll() {
            DirPoll::Changed => self.refresh_auto(),
            DirPoll::Lost => {
                self.watcher.stop();
                self.set_status("目标文件夹已不可用或无法监听，请重新选择文件夹", true);
            }
            DirPoll::Idle => {}
        }
    }

    fn first_unresolved_conflict(&self) -> Option<usize> {
        self.active_indices().into_iter().find(|&i| {
            let item = &self.items[i];
            item.status == ItemStatus::Conflict && item.resolution.is_none()
        })
    }

    /// 返回 (可见文件数, 已勾选数, 拟改名数, 待处理冲突数)
    fn counts(&self) -> (usize, usize, usize, usize) {
        let active = self.active_indices();
        let total_visible = self.visible_indices().len();
        let mut to_rename = 0usize;
        let mut unresolved = 0usize;
        for &i in &active {
            match self.items[i].status {
                ItemStatus::ToRename => to_rename += 1,
                ItemStatus::Conflict => match &self.items[i].resolution {
                    None => unresolved += 1,
                    Some(Resolution::Skip) => {}
                    Some(_) => to_rename += 1,
                },
                _ => {}
            }
        }
        (total_visible, active.len(), to_rename, unresolved)
    }

    fn execute(&mut self) {
        if self.show_conflict_dialog {
            return;
        }
        if self.first_unresolved_conflict().is_some() {
            self.show_conflict_dialog = true;
            return;
        }
        let dir = std::path::PathBuf::from(self.dir_input.trim());
        let active = self.active_indices();
        let active_set: std::collections::HashSet<usize> = active.iter().copied().collect();
        // 全量参与冲突占用计算，但未纳入执行范围的冲突项视为跳过，避免误覆盖或阻塞
        let effective: Vec<PlanItem> = self
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| {
                if !active_set.contains(&i)
                    && item.status == ItemStatus::Conflict
                    && item.resolution.is_none()
                {
                    let mut copy = item.clone();
                    copy.resolution = Some(Resolution::Skip);
                    copy
                } else {
                    item.clone()
                }
            })
            .collect();
        let active_names: std::collections::HashSet<String> = active
            .iter()
            .map(|&i| self.items[i].old_name.clone())
            .collect();
        let pairs = match engine::finalize_targets(&effective) {
            Ok(p) => p
                .into_iter()
                .filter(|(old, _)| active_names.contains(old))
                .collect::<Vec<_>>(),
            Err(e) => {
                self.set_status(e, true);
                return;
            }
        };
        if pairs.is_empty() {
            self.set_status("没有需要执行的文件名变更", false);
            return;
        }
        let count = pairs.len();
        self.watcher.suppress();
        if let Err(e) = engine::execute_pairs(&dir, &pairs) {
            self.set_status(e, true);
            return;
        }
        let record = UndoRecord {
            dir: dir.clone(),
            pairs,
        };
        if let Err(e) = config::save_undo(&record) {
            self.set_status(
                format!("已重命名 {count} 个文件，但撤销记录写入失败：{e}"),
                true,
            );
        } else {
            self.undo_available = true;
            self.set_status(
                format!("已完成 {count} 个文件重命名，可点击「撤销上次操作」还原"),
                false,
            );
        }
        self.scan();
    }

    fn undo(&mut self) {
        let Some(record) = config::load_undo() else {
            self.undo_available = false;
            self.set_status("没有可撤销的操作记录", true);
            return;
        };
        let dir = std::path::PathBuf::from(self.dir_input.trim());
        let norm = |p: &std::path::Path| {
            p.to_string_lossy()
                .trim_end_matches(['\\', '/'])
                .to_lowercase()
        };
        if norm(&dir) != norm(&record.dir) {
            self.set_status(
                format!(
                    "撤销记录对应的文件夹是「{}」，请先切换到该文件夹",
                    record.dir.display()
                ),
                true,
            );
            return;
        }
        self.watcher.suppress();
        match engine::undo_pairs(&dir, &record) {
            Ok(n) => {
                config::clear_undo();
                self.undo_available = false;
                self.set_status(format!("已撤销 {n} 个文件的重命名"), false);
                self.scan();
            }
            Err(e) => self.set_status(e, true),
        }
    }

    fn main_ui(&mut self, ui: &mut egui::Ui) {
        // 文件夹工具栏
        theme::card(theme::HEAD).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("目标文件夹").color(theme::MUTED));
                let input_width = (ui.available_width() - 250.0).max(240.0);
                let edit = ui.add_sized(
                    [input_width, 22.0],
                    egui::TextEdit::singleline(&mut self.dir_input)
                        .hint_text("选择或输入文件夹路径，输入停止后自动扫描"),
                );
                if edit.changed() {
                    self.path_edit_at = Some(Instant::now());
                }
                if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    self.scan();
                }
                if theme::secondary_btn("选择文件夹").ui(ui).clicked() {
                    if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                        self.dir_input = dir.to_string_lossy().to_string();
                        self.scan();
                    }
                }
                if theme::secondary_btn("? 帮助").ui(ui).clicked() {
                    self.show_help = true;
                }
            });
        });

        ui.add_space(8.0);
        let (total, checked, to_rename, unresolved) = self.counts();
        let allowed = self.allowed_exts();
        ui.horizontal(|ui| {
            ui.label(format!("显示 {} 个文件", total));
            ui.add_space(6.0);
            ui.label(format!("已勾选 {} 个", checked));
            ui.add_space(6.0);
            ui.label(format!("拟改名 {} 个", to_rename));
            if !allowed.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("仅处理 .{}", allowed.join(" / .")))
                        .color(theme::MUTED),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if unresolved > 0 {
                    ui.colored_label(theme::WARN, format!("待处理冲突 {unresolved} 个"));
                }
                let color = if self.status_is_error {
                    theme::ERROR
                } else {
                    theme::OK
                };
                ui.colored_label(color, &self.status_msg);
            });
        });

        ui.add_space(8.0);
        self.preview_ui(ui, total, to_rename);
        ui.add_space(10.0);
        self.rules_content(ui);
    }

    fn preview_ui(&mut self, ui: &mut egui::Ui, total: usize, to_rename: usize) {
        let visible = self.visible_indices();

        egui::Frame::default()
            .fill(theme::WINDOW_BG)
            .stroke(egui::Stroke::new(1.0, theme::BORDER))
            .corner_radius(egui::CornerRadius::same(6))
            .show(ui, |ui| {
                // 面板标题栏
                theme::full_bar(ui, theme::BAR, 38.0, |ui| {
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            theme::TITLE,
                            egui::RichText::new("文件预览").strong().size(15.0),
                        );
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("原文件名 → 改名后预览")
                                .size(13.0)
                                .color(theme::MUTED),
                        );
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.add_space(12.0);
                                if theme::tiny_btn("反选文件").ui(ui).clicked() {
                                    for &i in &visible {
                                        if i < self.selected.len() {
                                            self.selected[i] = !self.selected[i];
                                        }
                                    }
                                }
                                if theme::tiny_btn("全选文件").ui(ui).clicked() {
                                    for &i in &visible {
                                        if i < self.selected.len() {
                                            self.selected[i] = true;
                                        }
                                    }
                                }
                            },
                        );
                    });
                });

                // 列头（与数据行共用一条明显的竖向分割线）
                theme::full_bar_with_rect(ui, theme::HEAD, 32.0, |ui, bar| {
                    let split_x = bar.center().x - 6.0;
                    ui.painter().line_segment(
                        [egui::pos2(split_x, bar.top() + 3.0), egui::pos2(split_x, bar.bottom() - 3.0)],
                        egui::Stroke::new(1.5, theme::DIVIDER),
                    );
                    ui.columns(2, |cols| {
                        cols[0].add_space(12.0);
                        cols[0].colored_label(
                            theme::TITLE,
                            egui::RichText::new("原文件名").size(14.0).strong(),
                        );
                        cols[1].add_space(12.0);
                        cols[1].colored_label(
                            theme::TITLE,
                            egui::RichText::new("改名后预览").size(14.0).strong(),
                        );
                    });
                });

                // 逐行数据区，两栏共用一条滚动条
                let items = &self.items;
                let selected = &mut self.selected;
                let hover_pos = ui.ctx().pointer_hover_pos();
                let list_rect = ui.available_rect_before_wrap();
                let list_left = list_rect.min.x;
                let list_width = list_rect.width();
                let split_x = list_rect.center().x - 6.0;
                // 预览区独立滚动：无论是否选择文件夹，都固定为显示 10 个文件的高度；
                // 超过 10 个时在区域最右侧出现滚动条，原文件名与改名后预览同步滚动
                egui::ScrollArea::vertical()
                    .id_salt("preview_scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                    .max_height(PREVIEW_LIST_HEIGHT)
                    .show(ui, |ui| {
                        ui.set_row_height(26.0);
                        if visible.is_empty() {
                            let empty = egui::Rect::from_min_size(
                                egui::pos2(list_left, ui.cursor().min.y),
                                egui::vec2(list_width, 56.0),
                            );
                            ui.painter().rect_filled(empty, 0.0, theme::WINDOW_BG);
                            ui.painter().line_segment(
                                [
                                    egui::pos2(split_x, empty.top()),
                                    // 空列表时竖分割线仍贯穿整个固定高度区，保持两栏结构清晰
                                    egui::pos2(split_x, empty.top() + PREVIEW_LIST_HEIGHT),
                                ],
                                egui::Stroke::new(1.5, theme::DIVIDER),
                            );
                            ui.allocate_ui_with_layout(
                                empty.size(),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add_space(14.0);
                                    ui.colored_label(
                                        theme::MUTED,
                                        egui::RichText::new(
                                            "尚未选择文件夹，选择上方目录后将自动扫描",
                                        )
                                        .size(13.0),
                                    );
                                },
                            );
                            return;
                        }
                        for &idx in visible.iter() {
                            let row_rect = egui::Rect::from_min_size(
                                egui::pos2(list_left, ui.cursor().min.y),
                                egui::vec2(list_width, 26.0),
                            );
                            let item = &items[idx];
                            let hovered = hover_pos
                                .map(|p| row_rect.contains(p))
                                .unwrap_or(false);
                            let (row_bg, row_bar, row_hover) = theme::row_colors(item.status);
                            let bg = if hovered { row_hover } else { row_bg };
                            ui.painter().rect_filled(row_rect, 0.0, bg);
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(row_rect.min, egui::vec2(3.0, 26.0)),
                                0.0,
                                row_bar,
                            );
                            ui.painter().line_segment(
                                [
                                    egui::pos2(split_x, row_rect.top()),
                                    egui::pos2(split_x, row_rect.bottom()),
                                ],
                                egui::Stroke::new(1.5, theme::DIVIDER),
                            );

                            // 固定行宽，避免超长连续文件名把后续行的分栏向右推偏
                            ui.allocate_ui_with_layout(
                                egui::vec2(row_rect.width(), 26.0),
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                            ui.columns(2, |columns| {
                                columns[0].horizontal(|ui| {
                                    ui.add_space(11.0);
                                    if idx < selected.len() {
                                        ui.checkbox(&mut selected[idx], "");
                                    }
                                    let ext = engine::split_name(&item.old_name)
                                        .ext
                                        .unwrap_or_default();
                                    if !ext.is_empty() {
                                        theme::ext_badge(ui, &ext);
                                    }
                                    ui.add(egui::Label::new(&item.old_name).truncate());
                                });
                                columns[1].horizontal(|ui| {
                                    ui.add_space(11.0);
                                    if idx >= selected.len() || !selected[idx] {
                                        ui.colored_label(
                                            theme::DIM,
                                            "（未勾选，跳过）",
                                        );
                                        return;
                                    }
                                    match item.status {
                                        ItemStatus::Unchanged => {
                                            ui.colored_label(theme::DIM, "→");
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(&item.old_name)
                                                        .color(theme::DIM),
                                                )
                                                .truncate(),
                                            );
                                            ui.add_space(6.0);
                                            theme::badge(
                                                ui,
                                                "无需修改",
                                                theme::DIM,
                                                theme::WINDOW_BG,
                                            );
                                        }
                                        ItemStatus::EmptyResult => {
                                            ui.colored_label(
                                                theme::WARN,
                                                "（清理后为空，跳过）",
                                            );
                                        }
                                        ItemStatus::ToRename => {
                                            ui.colored_label(theme::DIM, "→");
                                            ui.add(egui::Label::new(&item.new_name).truncate());
                                            ui.add_space(6.0);
                                            theme::badge(
                                                ui,
                                                "将改名",
                                                theme::ACCENT,
                                                theme::WINDOW_BG,
                                            );
                                        }
                                        ItemStatus::Conflict => {
                                            let target = match &item.resolution {
                                                Some(Resolution::Skip) => {
                                                    "（跳过，保留原名）".to_string()
                                                }
                                                Some(Resolution::Custom(name)) => name.clone(),
                                                Some(Resolution::AutoNumber) => {
                                                    format!("{}（自动加序号）", item.new_name)
                                                }
                                                None => item.new_name.clone(),
                                            };
                                            ui.colored_label(theme::WARN, "!");
                                            ui.add(egui::Label::new(target).truncate());
                                            let text = match &item.resolution {
                                                None => format!(
                                                    "冲突：与「{}」重名",
                                                    item.conflict_with.as_deref().unwrap_or("")
                                                ),
                                                Some(Resolution::Skip) => "已跳过".to_string(),
                                                Some(Resolution::AutoNumber) => {
                                                    "已选加序号".to_string()
                                                }
                                                Some(Resolution::Custom(_)) => {
                                                    "已自定义".to_string()
                                                }
                                            };
                                            theme::badge(
                                                ui,
                                                &text,
                                                theme::ERROR,
                                                theme::WINDOW_BG,
                                            );
                                        }
                                    }
                                });
                            });
                                },
                            );
                        }
                    });

                // 底部操作栏
                theme::full_bar(ui, theme::HEAD, 56.0, |ui| {
                    ui.horizontal(|ui| {
                        if theme::large_secondary_btn(egui::RichText::new("扫描").size(15.0))
                            .ui(ui)
                            .clicked()
                        {
                            self.scan();
                        }
                        ui.add_space(20.0);
                        if theme::large_primary_btn(egui::RichText::new("执行重命名").size(15.0))
                            .ui(ui)
                            .clicked()
                        {
                            self.execute();
                        }
                        ui.add_space(20.0);
                        if theme::large_secondary_btn(
                            egui::RichText::new("撤销上次操作").size(15.0),
                        )
                        .ui(ui)
                        .clicked()
                        {
                            self.undo();
                        }
                        if !self.undo_available {
                            ui.add_space(14.0);
                            ui.label(
                                egui::RichText::new("两阶段改名，支持一键还原")
                                    .size(13.0)
                                    .color(theme::MUTED),
                            );
                        }
                    });
                });
            });
        let _ = (total, to_rename);
    }

    fn rules_content(&mut self, ui: &mut egui::Ui) {
        egui::Frame::default()
            .fill(theme::WINDOW_BG)
            .stroke(egui::Stroke::new(1.0, theme::BORDER))
            .corner_radius(egui::CornerRadius::same(6))
            .show(ui, |ui| {
                // 规则管理标题栏，点击展开或缩起
                theme::full_bar(ui, theme::BAR, 36.0, |ui| {
                    ui.horizontal(|ui| {
                        let arrow = if self.rules_open { "▾" } else { "▸" };
                        if theme::tiny_btn(format!("{arrow} 规则管理")).ui(ui).clicked() {
                            self.rules_open = !self.rules_open;
                        }
                        let enabled = self.rules.items.iter().filter(|r| r.enabled).count();
                        theme::badge(
                            ui,
                            &format!("{} 条生效", enabled),
                            theme::MUTED,
                            theme::WINDOW_BG,
                        );
                    });
                });

                if !self.rules_open {
                    return;
                }

                // 添加规则行
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_rule_text)
                            .desired_width(360.0)
                            .hint_text("输入要删除的内容，多个词组用 | 分隔"),
                    );
                    egui::ComboBox::from_label("")
                        .selected_text(self.new_rule_kind.label())
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut self.new_rule_kind,
                                RuleKind::Phrase,
                                "整段字符串",
                            );
                            ui.selectable_value(
                                &mut self.new_rule_kind,
                                RuleKind::Chars,
                                "单字符",
                            );
                        });
                    if theme::primary_btn("添加规则").ui(ui).clicked() {
                        let text = self.new_rule_text.clone();
                        if self.rules.add_rule(text, self.new_rule_kind) {
                            self.new_rule_text.clear();
                            self.rule_msg = "已添加规则，预览已同步更新".to_string();
                            self.scan();
                        } else {
                            self.rule_msg = "规则为空或已存在".to_string();
                        }
                    }
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.colored_label(
                        theme::TEXT,
                        egui::RichText::new(format!(
                            "规则列表（共 {} 条）",
                            self.rules.items.len()
                        ))
                        .strong(),
                    );
                    ui.separator();
                    if theme::tiny_btn("全选").ui(ui).clicked() {
                        for item in &mut self.rules.items {
                            item.enabled = true;
                        }
                        self.rule_msg = "已启用全部规则，预览已同步刷新".to_string();
                        self.scan();
                    }
                    if theme::tiny_btn("反选").ui(ui).clicked() {
                        for item in &mut self.rules.items {
                            item.enabled = !item.enabled;
                        }
                        self.rule_msg = "已反转规则生效状态，预览已同步刷新".to_string();
                        self.scan();
                    }
                    ui.separator();
                    ui.label(egui::RichText::new("仅处理扩展名：").color(theme::MUTED));
                    egui::ComboBox::from_id_salt("ext_filter")
                        .selected_text(self.ext_choice.label())
                        .show_ui(ui, |ui| {
                            for choice in [
                                ExtChoice::All,
                                ExtChoice::Epub,
                                ExtChoice::Pdf,
                                ExtChoice::Mobi,
                                ExtChoice::Azw3,
                                ExtChoice::Txt,
                                ExtChoice::Djvu,
                                ExtChoice::Fb2,
                                ExtChoice::Custom,
                            ] {
                                ui.selectable_value(&mut self.ext_choice, choice, choice.label());
                            }
                        });
                    if self.ext_choice == ExtChoice::Custom {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.custom_ext_input)
                                .desired_width(150.0)
                                .hint_text("如 epub,pdf"),
                        );
                    }
                });

                ui.add_space(4.0);
                let mut remove_idx: Option<usize> = None;
                let mut changed = false;
                // 规则区独立滚动：无论当前有几条规则，都固定为显示 6 条规则的高度；
                // 超过 6 条时在区域最右侧出现滚动条
                egui::ScrollArea::vertical()
                    .id_salt("rules_scroll")
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(egui::containers::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                    .max_height(RULES_LIST_HEIGHT)
                    .show(ui, |ui| {
                        ui.set_row_height(30.0);
                        for (i, item) in self.rules.items.iter_mut().enumerate() {
                            ui.horizontal(|ui| {
                                ui.add_space(6.0);
                                if ui.checkbox(&mut item.enabled, "").changed() {
                                    changed = true;
                                }
                                if item.builtin {
                                    ui.label(
                                        egui::RichText::new(&item.text).strong().color(theme::TEXT),
                                    );
                                } else {
                                    let resp = ui.add(egui::Label::new(&item.text).truncate());
                                    resp.on_hover_text(&item.text);
                                }
                                theme::badge(
                                    ui,
                                    item.kind.label(),
                                    if item.builtin {
                                        theme::ACCENT
                                    } else {
                                        theme::MUTED
                                    },
                                    if item.builtin {
                                        theme::ACCENT_SOFT
                                    } else {
                                        theme::HEAD
                                    },
                                );
                                if !item.builtin && theme::tiny_btn("删除").ui(ui).clicked() {
                                    remove_idx = Some(i);
                                }
                            });
                        }
                    });

                if let Some(idx) = remove_idx {
                    if self.rules.remove_rule(idx) {
                        self.rule_msg = "已删除规则，预览已同步更新".to_string();
                        self.scan();
                    }
                }
                if changed {
                    self.rule_msg = "规则生效状态已更新，预览已同步刷新".to_string();
                    self.scan();
                }

                ui.add_space(8.0);
                theme::full_bar(ui, theme::HEAD, 40.0, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .checkbox(
                                &mut self.rules.trim_edge_separators,
                                "去除清理后首尾残留的 - 与 _",
                            )
                            .changed()
                        {
                            self.scan();
                        }
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                ui.add_space(12.0);
                                ui.label(
                                    egui::RichText::new(&self.rule_msg)
                                        .size(13.0)
                                        .color(theme::MUTED),
                                );
                            if theme::tiny_btn("恢复默认").ui(ui).clicked() {
                                self.rules = Rules::default();
                                let _ = config::save_rules(&self.rules);
                                self.rule_msg = "已恢复默认规则".to_string();
                                self.scan();
                            }
                            if theme::secondary_btn("保存规则").ui(ui).clicked() {
                                match config::save_rules(&self.rules) {
                                    Ok(_) => {
                                        self.rule_msg = "规则已保存到本地配置".to_string()
                                    }
                                    Err(e) => self.rule_msg = e,
                                }
                            }
                        },
                    );
                    });
                });
            });
    }

    fn conflict_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_conflict_dialog {
            return;
        }
        let Some(idx) = self.first_unresolved_conflict() else {
            self.show_conflict_dialog = false;
            return;
        };
        let old = self.items[idx].old_name.clone();
        let new = self.items[idx].new_name.clone();
        let conflict_with = self.items[idx].conflict_with.clone().unwrap_or_default();

        egui::Window::new("重命名冲突，请选择处理方式")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                theme::card(theme::WINDOW_BG).show(ui, |ui| {
                    ui.label(format!("原文件名：{old}"));
                    ui.label(format!("清理后名称：{new}"));
                    ui.colored_label(theme::WARN, format!("与现有文件「{conflict_with}」重名"));
                    ui.add_space(8.0);

                    if theme::secondary_btn("跳过此项（保留原名）").ui(ui).clicked() {
                        self.apply_resolution(idx, Resolution::Skip);
                    }
                    if theme::primary_btn("自动加序号（如 名称 (1).epub）").ui(ui).clicked() {
                        self.apply_resolution(idx, Resolution::AutoNumber);
                    }

                    ui.add_space(6.0);
                    ui.label("或手动指定新文件名（需保留扩展名）：");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut self.custom_name)
                                .desired_width(280.0)
                                .hint_text("如 三体 (1).epub"),
                        );
                        if theme::secondary_btn("使用此名称").ui(ui).clicked() {
                            let name = self.custom_name.trim().to_string();
                            if name.is_empty()
                                || name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
                            {
                                self.set_status("自定义名称为空或含非法字符", true);
                            } else {
                                self.custom_name.clear();
                                self.apply_resolution(idx, Resolution::Custom(name));
                            }
                        }
                    });

                    ui.add_space(6.0);
                    ui.checkbox(
                        &mut self.apply_to_all,
                        "对本次所有冲突采用同一选择（自定义名称除外）",
                    );
                    if theme::tiny_btn("取消").ui(ui).clicked() {
                        self.show_conflict_dialog = false;
                    }
                });
            });
    }

    fn help_window(&mut self, ctx: &egui::Context) {
        if !self.show_help {
            return;
        }
        egui::Window::new(format!("使用帮助 · v{}", env!("CARGO_PKG_VERSION")))
            .collapsible(false)
            .resizable(false)
            .default_width(680.0)
            .default_height(560.0)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .open(&mut self.show_help)
            .show(ctx, |ui| {
                theme::card(theme::WINDOW_BG).show(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(500.0).show(ui, |ui| {
                        ui.colored_label(
                            theme::TITLE,
                            egui::RichText::new(format!(
                                "书籍文件名清理工具 v{}",
                                env!("CARGO_PKG_VERSION")
                            ))
                            .strong()
                            .size(15.0),
                        );
                        ui.label("批量删除下载书籍文件名中的站点名、网址、广告词与装饰符号，仅改主文件名，扩展名保持不变。");
                        ui.separator();

                        ui.strong("一、基本使用");
                        ui.label(
                            "1. 点击「选择文件夹」或手工输入路径，选定后自动扫描（仅处理当前目录，不进入子目录）。\n\
                             2. 目标文件夹内文件有新增、删除或改名时，预览会自动刷新；也可随时点底部「扫描」手动重新扫描。\n\
                             3. 上半部左栏为原文件名，右栏为改名后预览，逐行一一对应；文件较多时共用一条滚动条。\n\
                             4. 左栏勾选框决定该文件是否参与改名，可用「全选文件 / 反选文件」快速切换；未勾选行在右栏标注「未勾选，跳过」。\n\
                             5. 核对无误后点「执行重命名」；如需还原，点「撤销上次操作」。",
                        );

                        ui.add_space(6.0);
                        ui.strong("二、规则管理");
                        ui.label(
                            "• 输入要删除的字符或字符串，选择「整段字符串 / 单字符」后点「添加规则」；整段字符串规则可用 | 分隔多个词组，如 完结|精校版。\n\
                             • 每条规则后的勾选框控制该规则是否生效，可随时删除；「全选 / 反选」批量切换生效状态。\n\
                             • 「仅处理扩展名」限定预览与执行范围，支持常见电子书格式或自定义多个扩展名（逗号分隔）。\n\
                             • 规则勾选、增删与筛选变动即时刷新上方预览；点「保存规则」写入配置，「恢复默认」还原内置规则。\n\
                             • 内置开关：「自动识别网址片段」删除 www.xxx.com、xxx.cc 等任意站点网址；「合并连续空白」压缩多余空格；另可选去除清理后首尾残留的 - 与 _。",
                        );

                        ui.add_space(6.0);
                        ui.strong("三、重命名冲突");
                        ui.label(
                            "若清理后出现重名，会弹出对话框逐项选择：跳过此项（保留原名）、自动加序号（如 名称 (1).epub）、或手动指定新名称（需保留扩展名）。勾选「对本次所有冲突采用同一选择」可批量应用。",
                        );

                        ui.add_space(6.0);
                        ui.strong("四、安全机制");
                        ui.label(
                            "• 仅改主文件名，保留扩展名；跳过隐藏文件与系统文件。\n\
                             • 采用两阶段改名避免链式覆盖；执行后写入撤销记录，支持一键还原；若原文件名已被占用则提示而非覆盖。\n\
                             • 绿色软件：配置文件 rules.json 与 undo.json 位于 exe 所在目录，可随程序整体拷贝移动。\n\
                             • 自动刷新按文件名保留已勾选状态与已处理的冲突方案；手动点「扫描」则重置为全选并重新检测冲突。",
                        );

                    });
                });
            });
    }

    fn apply_resolution(&mut self, idx: usize, resolution: Resolution) {
        let active_set: std::collections::HashSet<usize> =
            self.active_indices().into_iter().collect();
        if self.apply_to_all && !matches!(resolution, Resolution::Custom(_)) {
            for (i, item) in self.items.iter_mut().enumerate() {
                if item.status == ItemStatus::Conflict
                    && item.resolution.is_none()
                    && active_set.contains(&i)
                {
                    item.resolution = Some(resolution.clone());
                }
            }
        } else {
            self.items[idx].resolution = Some(resolution);
        }
        if self.first_unresolved_conflict().is_none() {
            self.show_conflict_dialog = false;
        }
    }
}

impl eframe::App for CleanerApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // 每帧重新应用主题，确保视觉样式（含滚动条颜色）始终生效
        theme::apply(&ctx);

        // 路径输入防抖与目录变化自动刷新
        self.tick_auto(&ctx);

        // 首帧按最长规则行计算窗口宽度；高度由 main.rs 固定为 900px
        if !self.initial_sized {
            self.initial_sized = true;
            let size = self.desired_window_size(&ctx);
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::default()
                    .fill(theme::WINDOW_BG)
                    .inner_margin(egui::Margin {
                        left: 12,
                        right: 14,
                        top: 8,
                        bottom: 10,
                    }),
            )
            .show(ui, |ui| {
                // 无整体滚动条：预览与规则各自独立滚动，内容自适应高度
                ui.add_space(6.0);
                self.main_ui(ui);
            });
        self.conflict_dialog(&ctx);
        self.help_window(&ctx);
    }
}
