//! Secondary ordering of already authorized owner records. Never a fact confidence,
//! participant identity, admission criterion, or permission to skip clarification.
use crate::{contains, contract::s};
use regex::Regex;
use serde_json::Value;
use std::{collections::HashSet, sync::LazyLock};

// Independent subject or action cues. A long word repeated in a title is not
// multiple pieces of evidence. Keep adjacent n-grams within their clause.
static WORDS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[一-龥]{2,}|[a-z][a-z0-9_-]{1,}").unwrap());
static SEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"舒舒|有没有|怎么办|为什么|怎么|如何|哪个|还是|可以|我们|以前|当时|准备|这次|那次|什么|应该|然后|之前|需要|要不要|[的了和与在把到去给吗呢呀是有都再哪]").unwrap()
});
const CUES: &[&[&str]] = &[
    &["旧帖", "老帖", "早期发帖", "历史帖", "以前的帖子"],
    &[
        "检索",
        "查找",
        "翻不到",
        "搜不到",
        "找不到",
        "看不到",
        "哪里找",
        "找回",
    ],
    &[
        "实时",
        "即时",
        "快速",
        "短上下文",
        "低延迟",
        "随口",
        "快答",
        "秒回",
    ],
    &[
        "长期",
        "深度记忆",
        "历史查询",
        "很久以前",
        "久远",
        "很早之前",
        "很久之前",
        "长周期",
    ],
    &["区分", "分层", "分开", "分流", "分级", "拆开"],
    &["自测", "验收", "验证", "怎么验", "检查", "测试", "自检"],
    &[
        "逐级",
        "每级",
        "各级",
        "分阶段",
        "每个阶段",
        "每一阶段",
        "p级",
        "p0",
        "p1",
        "p2",
        "p3",
        "p4",
    ],
    &["多场景", "不同场景", "几个场景", "多个场景", "好几种场景"],
    &["排版", "布局", "版式", "排在一起", "编排", "图文排列"],
    &["矢量", "svg", "向量图"],
    &["小程序", "小应用", "小程式"],
    &["网页", "页面", "站点", "网站", "前端"],
    &[
        "出图",
        "先画",
        "先绘",
        "出一张图",
        "生成图片",
        "先做图",
        "画一张图",
    ],
    &["鼓点", "节拍", "重拍", "重鼓", "低音", "鼓组"],
    &[
        "更炸",
        "炸一点",
        "高潮",
        "重鼓",
        "重低音",
        "更有冲击",
        "强拍",
    ],
    &["角色", "视角", "立场", "身份", "代入", "角度"],
    &["分镜", "故事板", "分镜头", "宫格"],
];
pub struct Coverage<'a> {
    words: Vec<String>,
    cues: Vec<&'a [&'a str]>,
}
impl Coverage<'static> {
    pub fn query(q: &str) -> Self {
        let mut words = Vec::new();
        for m in WORDS.find_iter(&SEP.replace_all(q, " ")) {
            let t = m.as_str();
            if t.is_ascii() {
                words.push(t.to_owned());
                continue;
            }
            let chars: Vec<char> = t.chars().collect();
            words.extend(chars.windows(2).map(|w| w.iter().collect::<String>()));
            words.push(String::new());
        }
        words.truncate(80);
        let cues = CUES
            .iter()
            .copied()
            .filter(|family| family.iter().any(|t| contains(q, t)))
            .collect();
        Self { words, cues }
    }
    pub fn bonus(&self, row: &Value) -> f64 {
        let r = &row["record"];
        let fields = format!("{} {}", s(&r["title"]), s(&r["summary"])).to_lowercase();
        let mut used = HashSet::new();
        let mut skip = false;
        for t in &self.words {
            if skip {
                skip = false;
                continue;
            }
            if !t.is_empty() && contains(&fields, t) && used.insert(t) {
                skip = !t.is_ascii();
            }
        }
        let heading = s(&r["title"]).to_lowercase();
        let n = self
            .cues
            .iter()
            .filter(|f| f.iter().any(|t| contains(&fields, t)))
            .count();
        let anchors = self
            .cues
            .iter()
            .filter(|f| f.iter().any(|t| contains(&heading, t)))
            .count();
        if !self.cues.is_empty() && n == 0 {
            return 0.;
        }
        let evidence = used.len().saturating_sub(1).min(3) as f64 * 3.;
        let semantic = n.saturating_sub(1).min(2) as f64 * 7.;
        (evidence + semantic + 2.5 * anchors.min(2) as f64).min(12.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn row(t: &str) -> Value {
        json!({"record":{"title":t,"summary":t}})
    }
    #[test]
    fn repetition_is_not_independent_evidence() {
        let q = Coverage::query("蓝色 蓝色 蓝色");
        assert_eq!(q.bonus(&row("蓝色 蓝色 蓝色 蓝色")), 0.);
    }
    #[test]
    fn relevant_anchor_first_and_bounded() {
        let q = Coverage::query("分镜 验收 绿叶 河流 角色 版式");
        assert_eq!(q.bonus(&row("绿叶 河流")), 0.);
        let strong = q.bonus(&row("分镜 验收 绿叶 河流 角色 版式"));
        assert!(strong > q.bonus(&row("分镜")));
        assert!(strong <= 12.);
    }
}
