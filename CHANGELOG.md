# CHANGELOG

## v1.3.0 — 2026-12-25

### 程序图标

- 新增自定义图标：蓝色圆角底板 + 打开的书 + 闪光，寓意「把书名清理干净」
- **exe 文件图标**：`build.rs` 调用 Windows SDK 的 `rc.exe` 编译资源脚本，并通过 `cargo:rustc-link-arg-bins` 链接进 PE 的 `.rsrc` 节，资源管理器与快捷方式显示自定义图标；找不到 `rc.exe` 时仅告警、不阻断构建（可用 `RC_EXE` 指定路径）
- **窗口与任务栏图标**：`ViewportBuilder::with_icon` 配合 `eframe::icon_data::from_png_bytes(include_bytes!(...))`
- 图标资产：`assets/app.ico`（16/24/32/48/64/128/256 七档，BMP 格式兼容性最好）与 `assets/app.png`（256px RGBA）
- 附生成脚本 `tools/make_icon.py`（纯标准库：超采样绘制、盒式降采样抗锯齿、手写 PNG/ICO 编码），后续换图标直接改脚本重跑

---

## v1.2.0 — 2026-12-25

### 绿色软件（便携化）

- **配置文件改为与 exe 同目录**：`rules.json`、`undo.json` 不再写入 `%APPDATA%\BookNameCleaner`，整个文件夹可直接拷贝、移动或放 U 盘运行，不残留系统目录文件
- **路径取 `current_exe()` 而非 `current_dir()`**：从快捷方式、命令行或不同工作目录启动时，配置位置始终跟随 exe
- **旧配置自动迁移**：首次以 v1.2.0 启动且同目录无 `rules.json` 时，自动从旧 `%APPDATA%\BookNameCleaner` 复制 `rules.json` / `undo.json` 过来，只复制不删除，避免自定义规则丢失；用 `OnceLock` 保证只执行一次
- **保存失败提示带完整路径**：便于定位只读目录等写入问题
- 帮助窗口「安全机制」中的配置路径说明同步更新
- `.gitignore` 新增 `/rules.json`、`/undo.json`，避免把个人配置误提交

---

## v1.1.0 — 2026-12-25

### UI/UX 改进

- **去除单一整体滚动条**，文件预览和规则管理各自拥有独立滚动条
  - 两区均关闭 egui 默认的 `auto_shrink`，保证高度恒定、滚动条固定在各自区域最右侧
  - 预览区：固定高度为显示 10 个文件（260px），两栏（原文件名 / 改名后预览）在同一滚动区内同步滚动
  - 规则区：固定高度为显示 6 条规则（180px），超出后右侧出现滚动条
  - 滚动条改为 `VisibleWhenNeeded`：内容未超出时不显示，超出时才出现
- **滚动条样式优化**：floating 模式、常驻分配宽度 8px、滑块宽度 6px、最小长度 36px、全不透明前景色
- **空列表也保持固定高度**：未选择文件夹时预览区仍占满 10 行高度，竖分割线贯穿全区
- **窗口宽度自适应**：根据最长规则列表行自动调整宽度（+220px 余量）
- **窗口高度固定 900px**：去除扫描后自动增长逻辑，内容完整显示且底部无截断
- **字体大小提升**：Small 12px、Body 14px、Button 14px、Heading 19px
- **内边距优化**：CentralPanel 左右各 12/14px，避免状态文字贴边

### 功能修复

- **消除命令行窗口**：Windows PE subsystem 设为 `windows`，双击运行不再弹出黑色控制台
- **样式生效修复**：`ctx.set_visuals_of` / `ctx.style_mut_of` 同时写入 Light/Dark 两套主题，并每帧重新应用主题，确保字体和滚动条样式正确应用
- **命令行预览分支移除**：去除 `--preview` 命令行参数，纯 GUI 程序

### 项目文件

- `.gitignore` 新增 `/backup` 排除规则

---

## v1.0.0 — 初始发布

- 书籍文件名清理工具首次发布