# 书籍文件名清理工具（book-name-cleaner）

![Rust](https://img.shields.io/badge/Rust-edition%202024-orange) ![egui](https://img.shields.io/badge/egui-0.38-blue) ![Platform](https://img.shields.io/badge/Windows-10%2F11-informational) ![Version](https://img.shields.io/badge/version-1.3.0-green)

一个用 Rust + egui 编写的 Windows 桌面小工具，批量删除下载来的电子书文件名里的站点名、网址、广告词与装饰符号。**只改主文件名，扩展名保持不变**，规则可配置、改动可预览、执行可撤销。

## 下载

前往 [Releases](https://github.com/OLShopping/book-name-cleaner/releases/latest) 下载 `book-name-cleaner-v1.3.0-win64.zip`，解压到任意**可写**文件夹后双击 `book-name-cleaner.exe` 即可。无需安装、无需 .NET 运行库，Windows 10/11 x64 直接运行。

请勿放在 `C:\Program Files` 等只读目录：程序需要把配置文件写到 exe 同目录，写入会失败。

## 功能

- **双栏对照预览**：左栏「原文件名」、右栏「改名后预览」逐行一一对应，共用一条滚动条同步滚动；左栏勾选框决定该文件是否参与改名
- **可配置规则**：整段字符串 / 单字符 / 内置开关三类，支持增删、启停、全选与反选
- **即时预览**：规则勾选、增删与扩展名筛选的变动立即刷新上方预览
- **扩展名筛选**：全部文件，或仅 `.epub` / `.pdf` / `.mobi` / `.azw3` / `.txt` / `.djvu` / `.fb2`，也可用逗号分隔自定义多个扩展名
- **冲突处理**：清理后重名时，可逐项选择跳过、自动加序号（如 `名称 (1).epub`）或手动指定新名称，并可「对本次所有冲突采用同一选择」
- **一键撤销**：两阶段改名避免链式覆盖，执行后写入撤销记录，支持「撤销上次操作」还原
- **绿色软件**：配置文件与 exe 同目录，整个文件夹可随意拷贝、移动或放 U 盘

## 使用步骤

1. 点击「选择文件夹」或手工输入路径，再点「扫描」（仅处理当前目录，不进入子目录）。
2. 核对上方双栏预览；可用「全选文件 / 反选文件」快速调整参与改名的范围，未勾选行在右栏标注「未勾选，跳过」。
3. 在下方「规则管理」调整清理规则与扩展名筛选，预览会即时更新。
4. 核对无误后点「执行重命名」；如需还原，点「撤销上次操作」。

界面右上角的「? 帮助」内有完整的操作说明。

## 规则说明

| 类型 | 作用 | 示例 |
| --- | --- | --- |
| 整段字符串 | 删除连续词组，可用 `\|` 分隔多个词 | `完结\|精校版`、`最新网址\|txt下载` |
| 单字符 | 逐字符删除，仅作用于主文件名 | `【】[]()（）~!@#$^&*` |
| 内置开关 · 自动识别网址片段 | 识别并删除任意站点网址 | `www.xxx.com`、`xxx.cc` |
| 内置开关 · 合并连续空白 | 压缩多余空格并去除首尾空格 | — |

另有可选项「去除清理后首尾残留的 `-` 与 `_`」。默认自带 4 条规则（常见下载站广告词、装饰符号、两个内置开关）；点「保存规则」写入配置，点「恢复默认」还原内置规则。

## 安全机制

- 仅改主文件名，保留扩展名；跳过隐藏文件与系统文件
- 采用两阶段改名避免链式覆盖；若原文件名已被占用则提示而非覆盖
- 执行后写入 `undo.json`，支持一键还原；撤销记录会校验目标文件夹是否一致
- 只处理所选目录本身，不递归进入子目录

## 配置与数据文件

程序为绿色软件，不写注册表、不往系统目录留文件。首次运行会在 **exe 所在目录**生成：

| 文件 | 内容 |
| --- | --- |
| `rules.json` | 自定义规则列表与内置开关状态 |
| `undo.json` | 上次重命名的撤销记录 |

配置跟随 exe 走，从快捷方式或命令行启动也不会漂移。自 v1.2.0 起，首次运行时若同目录尚无 `rules.json`，会自动从旧版 `%APPDATA%\BookNameCleaner` 复制已有规则与撤销记录（只复制、不删除旧文件）。

请**整个文件夹一起移动**以保留规则与撤销记录；若只把 exe 单独拷到新目录，程序会重新生成默认配置。

## 从源码构建

```bash
git clone https://github.com/OLShopping/book-name-cleaner.git
cd book-name-cleaner
cargo build --release
```

产物为 `target\release\book-name-cleaner.exe`。需要 Rust 1.85 或更新版本（edition 2024）与 Windows；主要依赖 eframe/egui 0.38（glow / OpenGL）、rfd、serde、serde_json，运行时无额外依赖。

## 技术栈

Rust · egui / eframe 0.38 · glow (OpenGL) · rfd · serde / serde_json

## 更新日志

见 [CHANGELOG.md](CHANGELOG.md)。
