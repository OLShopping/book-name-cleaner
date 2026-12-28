use crate::rules::Rules;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemStatus {
    Unchanged,
    ToRename,
    Conflict,
    EmptyResult,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    Skip,
    AutoNumber,
    Custom(String),
}

#[derive(Debug, Clone)]
pub struct PlanItem {
    pub old_name: String,
    pub new_name: String,
    pub status: ItemStatus,
    pub conflict_with: Option<String>,
    pub resolution: Option<Resolution>,
}

#[derive(Debug, Clone)]
pub struct NameParts {
    pub stem: String,
    pub ext: Option<String>,
}

pub fn split_name(name: &str) -> NameParts {
    match name.rfind('.') {
        Some(pos) if pos > 0 => NameParts {
            stem: name[..pos].to_string(),
            ext: Some(name[pos + 1..].to_string()),
        },
        _ => NameParts {
            stem: name.to_string(),
            ext: None,
        },
    }
}

/// 解析用户输入的扩展名列表（支持逗号/空格/分号分隔，带或不带点号），返回小写无点扩展名
pub fn parse_ext_list(input: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for part in input.split(|c: char| {
        matches!(c, ',' | '，' | ';' | '；' | ' ' | '、' | '\t')
    }) {
        let ext = part.trim().trim_start_matches('.').to_ascii_lowercase();
        if !ext.is_empty() && !out.contains(&ext) {
            out.push(ext);
        }
    }
    out
}

/// 判断文件名扩展名是否属于允许列表；列表为空表示不限制
pub fn ext_matches(name: &str, allowed: &[String]) -> bool {
    if allowed.is_empty() {
        return true;
    }
    split_name(name)
        .ext
        .map(|e| {
            let e = e.to_ascii_lowercase();
            allowed.iter().any(|a| a == &e)
        })
        .unwrap_or(false)
}

/// 仅读取当前目录的文件名快照（排序；跳过隐藏与系统文件），不执行规则计算。
/// 供目录变化检测使用，开销约为完整建计划的 1/8。
pub fn snapshot_names(dir: &Path) -> Result<Vec<String>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("无法读取文件夹：{e}"))?;
    let mut names: Vec<String> = Vec::new();

    for entry in entries {
        let entry = entry.map_err(|e| format!("读取目录项失败：{e}"))?;
        let ft = entry
            .file_type()
            .map_err(|e| format!("读取文件类型失败：{e}"))?;
        if !ft.is_file() {
            continue;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
            const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;
            let md = entry
                .metadata()
                .map_err(|e| format!("读取文件属性失败：{e}"))?;
            if md.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 {
                continue;
            }
        }
        if let Some(name) = entry.file_name().to_str() {
            names.push(name.to_string());
        }
    }
    names.sort();
    Ok(names)
}

/// 为单个文件名生成改名计划项（不含冲突检测）
pub fn plan_item_for_name(old: &str, rules: &Rules) -> PlanItem {
    match rules.clean_file_name(old) {
        None => PlanItem {
            old_name: old.to_string(),
            new_name: old.to_string(),
            status: ItemStatus::EmptyResult,
            conflict_with: None,
            resolution: None,
        },
        Some(new) if &new == old => PlanItem {
            old_name: old.to_string(),
            new_name: new,
            status: ItemStatus::Unchanged,
            conflict_with: None,
            resolution: None,
        },
        Some(new) => PlanItem {
            old_name: old.to_string(),
            new_name: new,
            status: ItemStatus::ToRename,
            conflict_with: None,
            resolution: None,
        },
    }
}

/// 对已有计划项重新执行冲突检测：保留原名的文件占用其原名；拟改名依次占用目标名。
/// 调用方如需保留已处理的冲突方案，应在调用后按 old_name 回填仍为 Conflict 的项。
pub fn resolve_conflicts(items: &mut [PlanItem]) {
    let mut occupied: HashMap<String, String> = HashMap::new();
    for item in &*items {
        if matches!(item.status, ItemStatus::Unchanged | ItemStatus::EmptyResult) {
            occupied.insert(item.old_name.clone(), item.old_name.clone());
        }
    }
    for item in items.iter_mut() {
        if item.status != ItemStatus::ToRename {
            continue;
        }
        if let Some(owner) = occupied.get(&item.new_name) {
            item.status = ItemStatus::Conflict;
            item.conflict_with = Some(owner.clone());
        } else {
            occupied.insert(item.new_name.clone(), item.old_name.clone());
        }
    }
}

/// 扫描目录（仅当前目录、全部文件，跳过隐藏与系统文件）并生成改名计划
pub fn build_plan(dir: &Path, rules: &Rules) -> Result<Vec<PlanItem>, String> {
    let names = snapshot_names(dir)?;
    let mut items: Vec<PlanItem> = names
        .iter()
        .map(|old| plan_item_for_name(old, rules))
        .collect();
    resolve_conflicts(&mut items);
    Ok(items)
}

/// 汇总所有最终需要执行的 (原名, 新名) 映射；若有未解决的冲突或非法名称则返回错误
pub fn finalize_targets(items: &[PlanItem]) -> Result<Vec<(String, String)>, String> {
    let mut occupied: HashSet<String> = HashSet::new();
    for item in items {
        if matches!(item.status, ItemStatus::Unchanged | ItemStatus::EmptyResult)
            || item.resolution == Some(Resolution::Skip)
        {
            occupied.insert(item.old_name.clone());
        }
    }

    let mut pairs: Vec<(String, String)> = Vec::new();
    for item in items {
        let target = match item.status {
            ItemStatus::Unchanged | ItemStatus::EmptyResult => continue,
            ItemStatus::ToRename => item.new_name.clone(),
            ItemStatus::Conflict => match &item.resolution {
                None => return Err(format!("文件「{}」存在重命名冲突，尚未选择处理方式", item.old_name)),
                Some(Resolution::Skip) => continue,
                Some(Resolution::Custom(name)) => {
                    let name = name.trim().to_string();
                    if name.is_empty() {
                        return Err("自定义文件名不能为空".into());
                    }
                    if name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|']) {
                        return Err(format!("自定义文件名「{name}」包含 Windows 非法字符"));
                    }
                    name
                }
                Some(Resolution::AutoNumber) => {
                    let parts = split_name(&item.new_name);
                    let mut idx = 1usize;
                    loop {
                        let candidate = match &parts.ext {
                            Some(ext) => format!("{} ({}).{}", parts.stem, idx, ext),
                            None => format!("{} ({})", parts.stem, idx),
                        };
                        if !occupied.contains(&candidate) {
                            break candidate;
                        }
                        idx += 1;
                    }
                }
            },
        };

        if occupied.contains(&target) {
            return Err(format!("目标文件名「{target}」重复或已存在"));
        }
        occupied.insert(target.clone());
        pairs.push((item.old_name.clone(), target));
    }

    Ok(pairs)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UndoRecord {
    pub dir: PathBuf,
    pub pairs: Vec<(String, String)>,
}

/// 两阶段改名：先统一改到临时名，再改到目标名，避免链式覆盖与顺序依赖
pub fn execute_pairs(dir: &Path, pairs: &[(String, String)]) -> Result<(), String> {
    if pairs.is_empty() {
        return Ok(());
    }
    let existing: HashSet<String> = fs::read_dir(dir)
        .map_err(|e| format!("无法读取文件夹：{e}"))?
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
        .collect();

    let mut staged: Vec<(String, String, String)> = Vec::with_capacity(pairs.len());
    for (i, (old, _)) in pairs.iter().enumerate() {
        let mut tmp = format!(".bnc_tmp_{i}.renaming");
        let mut suffix = 0usize;
        while existing.contains(&tmp) {
            suffix += 1;
            tmp = format!(".bnc_tmp_{i}_{suffix}.renaming");
        }
        fs::rename(dir.join(old), dir.join(&tmp))
            .map_err(|e| format!("无法重命名「{old}」：{e}"))?;
        staged.push((old.clone(), tmp, String::new()));
    }

    for (idx, (_, target)) in pairs.iter().enumerate() {
        let tmp = &staged[idx].1;
        if let Err(e) = fs::rename(dir.join(tmp), dir.join(target)) {
            // 尽力回滚尚未进入第二阶段的临时文件
            for (old, tmp_name, _) in &staged[idx..] {
                let _ = fs::rename(dir.join(tmp_name), dir.join(old));
            }
            return Err(format!("无法重命名「{tmp}」→「{target}」：{e}"));
        }
    }
    Ok(())
}

/// 按撤销记录还原上次改名，返回实际还原的数量
pub fn undo_pairs(dir: &Path, record: &UndoRecord) -> Result<usize, String> {
    let current: HashSet<String> = fs::read_dir(dir)
        .map_err(|e| format!("无法读取文件夹：{e}"))?
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
        .collect();

    let valid: Vec<(String, String)> = record
        .pairs
        .iter()
        .filter(|(old, new)| current.contains(new) && !current.contains(old))
        .cloned()
        .collect();
    let reversed: Vec<(String, String)> = valid.iter().map(|(o, n)| (n.clone(), o.clone())).collect();
    execute_pairs(dir, &reversed)?;
    Ok(reversed.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("bnc_test_{tag}_{nanos}"));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 通过 BNC_TEST_DIR 指定真实文件副本目录时，执行完整「扫描→改名→撤销」闭环验证
    #[test]
    fn e2e_on_real_book_copy() {
        let Ok(dir_str) = std::env::var("BNC_TEST_DIR") else {
            return;
        };
        let dir = PathBuf::from(dir_str);
        let rules = Rules::default();
        let items = build_plan(&dir, &rules).unwrap();
        let before: HashSet<String> = items.iter().map(|i| i.old_name.clone()).collect();
        assert!(items.iter().any(|i| {
            i.old_name == "Liu Bai - SoBooKs.cc.epub" && i.new_name == "Liu Bai.epub"
        }));

        let pairs = finalize_targets(&items).unwrap();
        assert!(!pairs.is_empty());
        execute_pairs(&dir, &pairs).unwrap();
        for (old, new) in &pairs {
            assert!(dir.join(new).exists(), "改名后缺少 {new}");
            assert!(!dir.join(old).exists(), "旧名仍存在 {old}");
        }

        let record = UndoRecord {
            dir: dir.clone(),
            pairs,
        };
        assert_eq!(undo_pairs(&dir, &record).unwrap(), record.pairs.len());
        let after: HashSet<String> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter_map(|e| e.file_name().to_str().map(|s| s.to_string()))
            .collect();
        assert_eq!(before, after, "撤销后文件集合应与原状一致");
    }

    #[test]
    fn ext_filter_parses_and_matches_case_insensitively() {
        let allowed = parse_ext_list(" .EPUB, pdf；mobi  epub ");
        assert_eq!(allowed, vec!["epub", "pdf", "mobi"]);
        assert!(ext_matches("三体.epub", &allowed));
        assert!(ext_matches("三体.EPUB", &allowed));
        assert!(!ext_matches("三体.txt", &allowed));
        assert!(ext_matches("三体.txt", &[]));
    }

    #[test]
    fn plan_conflict_autonumber_execute_and_undo() {
        let dir = temp_dir("flow");
        fs::write(dir.join("三体【www.a.com】.epub"), b"1").unwrap();
        fs::write(dir.join("三体.epub"), b"2").unwrap();
        fs::write(dir.join("【清洗】.pdf"), b"3").unwrap();

        let rules = Rules::default();
        let mut items = build_plan(&dir, &rules).unwrap();
        assert_eq!(
            items
                .iter()
                .filter(|i| i.status == ItemStatus::Conflict)
                .count(),
            1
        );
        for item in &mut items {
            if item.status == ItemStatus::Conflict {
                item.resolution = Some(Resolution::AutoNumber);
            }
        }

        let pairs = finalize_targets(&items).unwrap();
        assert_eq!(pairs.len(), 2);
        assert!(pairs.contains(&(
            "三体【www.a.com】.epub".to_string(),
            "三体 (1).epub".to_string()
        )));
        assert!(pairs.contains(&("【清洗】.pdf".to_string(), "清洗.pdf".to_string())));

        execute_pairs(&dir, &pairs).unwrap();
        assert!(dir.join("三体 (1).epub").exists());
        assert!(dir.join("清洗.pdf").exists());
        assert!(dir.join("三体.epub").exists());

        let record = UndoRecord {
            dir: dir.clone(),
            pairs,
        };
        assert_eq!(undo_pairs(&dir, &record).unwrap(), 2);
        assert!(dir.join("三体【www.a.com】.epub").exists());
        assert!(dir.join("【清洗】.pdf").exists());

        fs::remove_dir_all(&dir).unwrap();
    }
}
