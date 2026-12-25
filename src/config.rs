use crate::engine::UndoRecord;
use crate::rules::Rules;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 绿色软件：配置文件与可执行文件放在同一目录。
/// 用 current_exe 而不是 current_dir，避免从快捷方式或命令行启动时工作目录不同导致配置位置漂移。
fn portable_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// 旧版本把配置写在 %APPDATA%\BookNameCleaner。首次以绿色版启动时把已有配置复制到程序目录，
/// 避免用户自定义规则与撤销记录丢失；只复制、不删除旧文件。
fn migrate_legacy_config(dir: &Path) {
    let Ok(base) = std::env::var("APPDATA") else {
        return;
    };
    let legacy = PathBuf::from(base).join("BookNameCleaner");
    for name in ["rules.json", "undo.json"] {
        let dst = dir.join(name);
        if !dst.exists() {
            let src = legacy.join(name);
            if src.is_file() {
                let _ = fs::copy(src, dst);
            }
        }
    }
}

static CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn config_dir() -> PathBuf {
    CONFIG_DIR
        .get_or_init(|| {
            let dir = portable_dir();
            migrate_legacy_config(&dir);
            dir
        })
        .clone()
}

pub fn load_rules() -> Rules {
    let path = config_dir().join("rules.json");
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| Rules::from_json_str(&s))
        .unwrap_or_default()
}

#[allow(dead_code)]
pub fn save_rules(rules: &Rules) -> Result<(), String> {
    let path = config_dir().join("rules.json");
    let json = serde_json::to_string_pretty(rules).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("保存规则失败（{}）：{e}", path.display()))
}

pub fn load_undo() -> Option<UndoRecord> {
    let path = config_dir().join("undo.json");
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
}

pub fn save_undo(record: &UndoRecord) -> Result<(), String> {
    let path = config_dir().join("undo.json");
    let json = serde_json::to_string_pretty(record).map_err(|e| e.to_string())?;
    fs::write(&path, json).map_err(|e| format!("写入撤销记录失败（{}）：{e}", path.display()))
}

pub fn clear_undo() {
    let _ = fs::remove_file(config_dir().join("undo.json"));
}
