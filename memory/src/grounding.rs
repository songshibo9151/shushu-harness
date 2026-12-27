//! Negative evidence for *single-result* answers. Wide retrieval is allowed to
//! find related material. It is not permission to state a specific fact.
use regex::Regex;
use std::sync::LazyLock;
static QUOTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"[《「【『“‘"]([^》」】』”’"\r\n]{1,100})[》」】』”’"]"#).unwrap()
});
static CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[a-z][a-z0-9._-]*[0-9][a-z0-9._-]*|[0-9]{3,}[a-z0-9_-]*").unwrap()
});
static NEGATION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?:不让|禁止|从不|绝不|不打算|不能|不许|不再|不希望|不准|不要)[^，。！？；\n]{0,7}(复用|分享|演示|加入|采用|去掉|移除|生成|使用|展示|制作|开发|推荐|公开)").unwrap()
});
static REVERSE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"先(?:写|做|开发)?(?:代码|前端|程序|开发|实现).{0,8}(?:后|再)(?:画|出|设计|制图)")
        .unwrap()
});
static QUESTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"^(?:舒舒|[ ，。！？?]|还记得|咱们|我们|那个|这个|以前|当时|之前|后来|那次|上次|的|项目|作品|方案|产品|设计|工具|是|怎么|如何|选|做|了|安排|哪|个|吗|呢|来着|什么|处理|定|确定|说|讨论|过|结果|怎样|情况|流程|为啥|为什么|最终|当初)+$").unwrap()
});

static POSITIVE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?:打算|决定|要|确认|需要)(?:给.{0,8})?(?:加|配)(?:上|了)?(?:声音|配音|音频|声轨|旁白)",
    )
    .unwrap()
});
static WITHOUT_SOUND: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:没|不|无需|省掉|取消|放弃)[^，。；？！\n]{0,7}(?:声音|配音|音频|声轨|旁白)")
        .unwrap()
});
static ACTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?:让|供|支持|允许)(?:自己|用户|大家|学员|学生|他人|其他人)?(?:可以|去|来)?(?:展示|晒出|展出)(?:自己的|个人|原创)?(?:作品|创作)").unwrap()
});
static UNSPECIFIED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"^(?:舒舒[，, ]*)?(?:还记得|咱们|我们|以前|之前|上次|当时|那[个段条部张]|这[个段条部张]|的|[ ，,])+(?:作品|项目|方案|视频|短片|封面|海报|产品|设计)(?:的)?(?:配音|风格|颜色|字体|素材|构图|内容|排版|步骤|预算|报价|安排|结果)(?:是|要|以前|当时|具体|怎么|什么|如何|怎样|多少|哪一个|哪个|做|用|定|选|安排|决定|说|来着|了|的|吗|呢|[，。！？? ])+$").unwrap()
});

pub(crate) fn consistent(q: &str, text: &str) -> bool {
    if QUESTION.is_match(q)
        || UNSPECIFIED.is_match(q)
        || QUOTED.captures_iter(q).any(|c| !text.contains(&c[1]))
        || CODE
            .find_iter(q)
            .any(|m| !super::contains(text, m.as_str()))
    {
        return false;
    }
    // Do not infer an affirmative action from an absence or vice versa.
    let contrast = q.contains("有没有") || q.contains("是否") || q.contains("还是");
    if !contrast
        && (NEGATION
            .captures_iter(q)
            .any(|c| !NEGATION.captures_iter(text).any(|m| m[1] == c[1]))
            || REVERSE.is_match(q) && !REVERSE.is_match(text)
            || WITHOUT_SOUND.is_match(q) && !WITHOUT_SOUND.is_match(text)
            || POSITIVE.is_match(q)
                && !WITHOUT_SOUND.is_match(q)
                && (!POSITIVE.is_match(text) || WITHOUT_SOUND.is_match(text))
            || ACTION.is_match(q)
                && !q.contains("没")
                && !q.contains("不")
                && (!ACTION.is_match(text)
                    || text.contains("不让")
                    || text.contains("没有让")
                    || text.contains("不允许")))
    {
        return false;
    }
    for words in [
        &["课件", "教案", "教学材料"][..],
        &["短视频平台", "抖音", "快手"][..],
        &["情绪指数", "情绪指标", "情绪面板", "情绪状态"][..],
    ] {
        if words.iter().any(|w| q.contains(w)) && !words.iter().any(|w| text.contains(w)) {
            return false;
        }
    }
    true
}

#[test]
fn evidence_not_just_shared_words() {
    for (q, yes, no) in [
        ("之前的“青屿”音乐短片", "青屿音乐短片", "青色岛屿音乐短片"),
        ("第一次演示版本a728", "a728 首次演示", "a728b 二次演示"),
        ("当时打算配音频", "我们决定配音频", "我们没打算配音频"),
        ("不打算配音频", "那次不配声音", "我们打算配音频"),
        ("不让别人复用", "禁止复用", "教别人复用"),
        ("先开发再出图", "先写代码后设计", "先设计后开发"),
    ] {
        assert!(consistent(q, yes));
        assert!(!consistent(q, no));
    }
    assert!(!consistent(
        "以前的那个作品的构图是怎么做的？",
        "曾经用对角线构图"
    ));
}
