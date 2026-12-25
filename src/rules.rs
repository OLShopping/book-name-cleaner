use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RuleKind {
    /// 整段字符串：删除连续的网址、站点名、广告词
    Phrase,
    /// 单字符：逐字符删除，仅作用于主文件名
    Chars,
    /// 内置开关：自动识别并删除网址片段
    UrlDetect,
    /// 内置开关：合并连续空白并去除首尾空格
    SpaceCollapse,
}

impl RuleKind {
    pub fn label(self) -> &'static str {
        match self {
            RuleKind::Phrase => "整段字符串",
            RuleKind::Chars => "单字符",
            RuleKind::UrlDetect | RuleKind::SpaceCollapse => "内置开关",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuleItem {
    pub text: String,
    pub kind: RuleKind,
    pub enabled: bool,
    pub builtin: bool,
}

impl RuleItem {
    pub fn phrase(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            kind: RuleKind::Phrase,
            enabled: true,
            builtin: false,
        }
    }

    pub fn builtin(kind: RuleKind) -> Self {
        let text = match kind {
            RuleKind::UrlDetect => "自动识别网址片段",
            RuleKind::SpaceCollapse => "合并连续空白",
            _ => "",
        };
        Self {
            text: text.to_string(),
            kind,
            enabled: true,
            builtin: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rules {
    pub items: Vec<RuleItem>,
    #[serde(default)]
    pub trim_edge_separators: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Deserialize)]
struct LegacyRules {
    delete_phrases: Vec<String>,
    delete_chars: String,
    #[serde(default = "default_true")]
    remove_url_like: bool,
    #[serde(default)]
    collapse_spaces: bool,
    #[serde(default)]
    trim_edge_separators: bool,
}

impl Default for Rules {
    fn default() -> Self {
        let items: Vec<RuleItem> = vec![
            // 整段字符串规则支持用 | 分隔多个词组，一条覆盖常见下载站广告词
            RuleItem::phrase(
                "最新网址|请收藏|收藏本站|永久网址|备用网址|txt全集下载|txt下载|电子书下载|免费下载|在线阅读|全文阅读|最新章节",
            ),
            RuleItem {
                text: "【】[]()（）{}〈〉「」『』~!@#$^&*_+=`|;:,?！＠＃＄＾＆＋＝｜；：，？"
                    .to_string(),
                kind: RuleKind::Chars,
                enabled: true,
                builtin: false,
            },
            RuleItem::builtin(RuleKind::UrlDetect),
            RuleItem::builtin(RuleKind::SpaceCollapse),
        ];
        Self {
            items,
            trim_edge_separators: true,
        }
    }
}

impl Rules {
    /// 兼容旧版配置格式（delete_phrases / delete_chars）
    pub fn from_json_str(s: &str) -> Option<Self> {
        if let Ok(new) = serde_json::from_str::<Self>(s) {
            return Some(new);
        }
        let old: LegacyRules = serde_json::from_str(s).ok()?;
        let mut items: Vec<RuleItem> = old
            .delete_phrases
            .into_iter()
            .map(RuleItem::phrase)
            .collect();
        if !old.delete_chars.is_empty() {
            items.push(RuleItem {
                text: old.delete_chars,
                kind: RuleKind::Chars,
                enabled: true,
                builtin: false,
            });
        }
        let mut url = RuleItem::builtin(RuleKind::UrlDetect);
        url.enabled = old.remove_url_like;
        let mut space = RuleItem::builtin(RuleKind::SpaceCollapse);
        space.enabled = old.collapse_spaces;
        items.push(url);
        items.push(space);
        Some(Self {
            items,
            trim_edge_separators: old.trim_edge_separators,
        })
    }

    pub fn add_rule(&mut self, text: String, kind: RuleKind) -> bool {
        let text = text.trim().to_string();
        if text.is_empty() || kind == RuleKind::UrlDetect || kind == RuleKind::SpaceCollapse {
            return false;
        }
        if self
            .items
            .iter()
            .any(|r| r.kind == kind && r.text == text)
        {
            return false;
        }
        self.items.insert(
            0,
            RuleItem {
                text,
                kind,
                enabled: true,
                builtin: false,
            },
        );
        true
    }

    pub fn remove_rule(&mut self, index: usize) -> bool {
        if let Some(item) = self.items.get(index) {
            if !item.builtin {
                self.items.remove(index);
                return true;
            }
        }
        false
    }

    pub fn is_enabled(&self, kind: RuleKind) -> bool {
        self.items
            .iter()
            .any(|r| r.kind == kind && r.enabled)
    }

    /// 仅清理主文件名，扩展名保持不变。返回 None 表示清理后文件名为空，应跳过。
    /// 按最后一个 '.' 拆分而非 Path，避免文件名中的网址含 '/' 时被当作路径分隔符。
    pub fn clean_file_name(&self, file_name: &str) -> Option<String> {
        let (stem, ext) = match file_name.rfind('.') {
            Some(pos) if pos > 0 => (&file_name[..pos], Some(&file_name[pos + 1..])),
            _ => (file_name, None),
        };
        let new_stem = self.clean_stem(stem);
        if new_stem.is_empty() {
            return None;
        }
        Some(match ext {
            Some(e) => format!("{}.{}", new_stem, e),
            None => new_stem,
        })
    }

    pub fn clean_stem(&self, stem: &str) -> String {
        let mut s = stem.to_string();

        // 0. 内置：识别并删除网址片段
        if self.is_enabled(RuleKind::UrlDetect) {
            s = remove_url_like(&s);
        }

        // 1. 整段字符串：一条规则可用 | 分隔多个词组；长串优先，避免短串抢先匹配
        let mut phrases: Vec<&str> = Vec::new();
        for item in self
            .items
            .iter()
            .filter(|r| r.enabled && r.kind == RuleKind::Phrase)
        {
            for part in item.text.split('|') {
                let phrase = part.trim();
                if !phrase.is_empty() {
                    phrases.push(phrase);
                }
            }
        }
        phrases.sort_by_key(|p| std::cmp::Reverse(p.chars().count()));
        for phrase in phrases {
            s = s.replace(phrase, "");
        }

        // 2. 单字符：合并所有已启用字符规则
        let mut forbidden: Vec<char> = Vec::new();
        for item in self
            .items
            .iter()
            .filter(|r| r.enabled && r.kind == RuleKind::Chars)
        {
            for c in item.text.chars() {
                if !forbidden.contains(&c) {
                    forbidden.push(c);
                }
            }
        }
        if !forbidden.is_empty() {
            s = s.chars().filter(|c| !forbidden.contains(c)).collect();
        }

        // 3. 内置：合并连续空白
        if self.is_enabled(RuleKind::SpaceCollapse) {
            let mut out = String::with_capacity(s.len());
            let mut last_was_space = false;
            for c in s.chars() {
                if c.is_whitespace() {
                    if !last_was_space {
                        out.push(' ');
                        last_was_space = true;
                    }
                } else {
                    out.push(c);
                    last_was_space = false;
                }
            }
            s = out.trim().to_string();
        }

        // 4. 可选：去除首尾残留分隔符
        if self.trim_edge_separators {
            s = s
                .trim_matches(|c: char| c == '-' || c == '_' || c.is_whitespace())
                .to_string();
        }

        s
    }
}

/// 识别并删除 URL 样式的连续 ASCII 片段（如 www.xxx.com、https://a.b.com/path）
fn remove_url_like(s: &str) -> String {
    const TLD: &[&str] = &[
        ".com", ".net", ".org", ".cn", ".cc", ".xyz", ".top", ".info", ".biz", ".edu", ".gov",
        ".io", ".me", ".tv",
    ];

    fn is_url_token(token: &str) -> bool {
        let lower = token.to_ascii_lowercase();
        if lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("www.")
        {
            return true;
        }
        let has_letter = lower.chars().any(|c| c.is_ascii_alphabetic());
        has_letter && TLD.iter().any(|t| lower.contains(t))
    }

    let mut out = String::with_capacity(s.len());
    let mut token = String::new();
    for c in s.chars().chain(std::iter::once('\0')) {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '/') {
            token.push(c);
        } else {
            if !is_url_token(&token) {
                out.push_str(&token);
            }
            token.clear();
            if c != '\0' {
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_phrases_before_chars() {
        let rules = Rules::default();
        assert_eq!(
            rules.clean_file_name("三体【www.xxxx.com】.epub").unwrap(),
            "三体.epub"
        );
    }

    #[test]
    fn removes_url_without_www_prefix() {
        let rules = Rules::default();
        assert_eq!(
            rules.clean_file_name("三体【xxxx.com】.epub").unwrap(),
            "三体.epub"
        );
    }

    #[test]
    fn preserves_extension_and_content_inside_brackets() {
        let rules = Rules::default();
        assert_eq!(
            rules.clean_file_name("(刘慈欣)三体(全集).pdf").unwrap(),
            "刘慈欣三体全集.pdf"
        );
    }

    #[test]
    fn empty_result_returns_none() {
        let rules = Rules::default();
        assert_eq!(rules.clean_file_name("【】.epub"), None);
    }

    #[test]
    fn disabled_rule_does_not_apply() {
        let mut rules = Rules::default();
        let idx = rules
            .items
            .iter()
            .position(|r| r.kind == RuleKind::Chars)
            .unwrap();
        rules.items[idx].enabled = false;
        assert_eq!(
            rules.clean_file_name("【三体】.epub").unwrap(),
            "【三体】.epub"
        );
    }

    #[test]
    fn cleans_real_downloaded_book_names() {
        let rules = Rules::default();
        let cases = [
            ("Liu Bai - SoBooKs.cc.epub", "Liu Bai.epub"),
            ("Liu Bai - SoBooKs.cc.pdf", "Liu Bai.pdf"),
            ("Liu Bai - SoBooKs.cc.zip", "Liu Bai.zip"),
            ("UML基础、案例与应用[lunarora.com].epub", "UML基础、案例与应用.epub"),
            ("像运动员一样思考[lunarora.com].epub", "像运动员一样思考.epub"),
            ("吴德口述[lunarora.com].pdf", "吴德口述.pdf"),
            ("莎士比亚十四行诗集[lunarora.com].epub", "莎士比亚十四行诗集.epub"),
            ("21天学通51单片机开发.epub", "21天学通51单片机开发.epub"),
            ("发现利润区.epub", "发现利润区.epub"),
            ("恰到好处的帮助.epub", "恰到好处的帮助.epub"),
        ];
        for (old, expected) in cases {
            assert_eq!(rules.clean_file_name(old).as_deref(), Some(expected), "{old}");
        }
    }

    #[test]
    fn default_rules_are_compact_and_keep_all_ad_terms() {
        let rules = Rules::default();
        assert_eq!(rules.items.len(), 4);
        let cases = [
            ("三体【最新网址】.epub", "三体.epub"),
            ("三体【请收藏】.epub", "三体.epub"),
            ("三体_收藏本站.epub", "三体.epub"),
            ("三体【永久网址】.epub", "三体.epub"),
            ("三体【备用网址】.epub", "三体.epub"),
            ("三体txt全集下载.epub", "三体.epub"),
            ("三体 txt下载.epub", "三体.epub"),
            ("三体【电子书下载】.epub", "三体.epub"),
            ("三体【免费下载】.epub", "三体.epub"),
            ("三体【在线阅读】.epub", "三体.epub"),
            ("三体【全文阅读】.epub", "三体.epub"),
            ("三体【最新章节】.epub", "三体.epub"),
            ("三体【www.xxxx.com】.epub", "三体.epub"),
            ("三体【https://a.b.com】.epub", "三体.epub"),
        ];
        for (old, expected) in cases {
            assert_eq!(rules.clean_file_name(old).as_deref(), Some(expected), "{old}");
        }
    }

    #[test]
    fn pipe_separated_phrase_rule_can_be_disabled() {
        let mut rules = Rules::default();
        assert!(rules.add_rule("完结|精校版|全本".into(), RuleKind::Phrase));
        assert_eq!(
            rules.clean_file_name("三体【完结精校版】.epub").unwrap(),
            "三体.epub"
        );
        rules.items[0].enabled = false;
        assert_eq!(
            rules.clean_file_name("三体【完结】.epub").unwrap(),
            "三体完结.epub"
        );
        assert_eq!(
            rules.clean_file_name("三体【最新网址】.epub").unwrap(),
            "三体.epub"
        );
    }

    #[test]
    fn custom_rule_and_migration_work() {
        let mut rules = Rules::default();
        assert!(rules.add_rule("完结".into(), RuleKind::Phrase));
        assert_eq!(
            rules.clean_file_name("三体【完结】.epub").unwrap(),
            "三体.epub"
        );
        let legacy = r#"{"delete_phrases":["测试站"],"delete_chars":"【】","remove_url_like":true,"collapse_spaces":true}"#;
        let migrated = Rules::from_json_str(legacy).unwrap();
        assert_eq!(
            migrated.clean_file_name("【书名】测试站.epub").unwrap(),
            "书名.epub"
        );
    }
}
