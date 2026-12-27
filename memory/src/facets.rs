//! Owner-only local concept matching. No answer IDs or stored queries.
//! Require independent cues, e.g. target medium plus intended transformation.
use super::{LazyLock, Regex, contains};
static FAMILIES: LazyLock<Vec<Vec<&'static str>>> = LazyLock::new(|| {
    let f: Vec<_> = include_str!("concepts.txt")
        .lines()
        .map(|l| l.split_whitespace().collect())
        .collect();
    assert!(f.len() <= 128);
    f
});
static NEG_AUDIO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?:没|不|无|省掉|去掉|放弃)[^，。！？、；\n]{0,6}(?:声音|配音|音频|声轨|旁白|配声)",
    )
    .unwrap()
});
static AUDIO: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:加上|配上|需要|打算|要|配|做)(?:声音|音频|声轨|旁白|配音)").unwrap()
});
static PAIR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"([一-龥a-z0-9]{2,8})(?:和|与|、)([一-龥a-z0-9]{2,8}?)(?:当时|现在|之前)?(?:分别|各自)",
    )
    .unwrap()
});

#[derive(Default, Clone, Copy)]
pub(super) struct Facets {
    mask: u128,
    audio: i8,
}
impl Facets {
    pub fn question(s: &str) -> Self {
        // A yes/no question is not a negative statement.
        Self::new(&s.replace("有没有", "是否").replace("有无", "是否"))
    }
    pub fn new(s: &str) -> Self {
        let mut mask = 0;
        for (i, f) in FAMILIES.iter().enumerate() {
            if f.iter().any(|w| contains(s, w)) {
                mask |= 1 << i;
            }
        }
        let audio = if NEG_AUDIO.is_match(s) {
            -1
        } else if AUDIO.is_match(s) {
            1
        } else {
            0
        };
        Self { mask, audio }
    }
    pub fn joint(q: &str) -> Option<(&str, &str)> {
        let cap = PAIR.captures(q)?;
        Some((cap.get(1)?.as_str(), cap.get(2)?.as_str()))
    }
    pub fn score(self, doc: Self, title: Self) -> f64 {
        let n = (self.mask & doc.mask).count_ones();
        if self.audio * doc.audio < 0 {
            return -24.;
        }
        if n < 2 {
            return 0.;
        }
        let title = (self.mask & title.mask).count_ones().min(3);
        let polar = if self.audio != 0 && self.audio == doc.audio {
            20.
        } else {
            0.
        };
        14. + 14. * f64::from(n.min(5) - 2) + 3. * f64::from(title) + polar
    }
}
