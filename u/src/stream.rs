//! U 0.3 | Per-process facts, provisional views and exact incremental aggregation.
//!
//! The authoritative array changes only on acceptance. Every other structure may
//! be discarded without changing program meaning. All inputs are decoded first.
use std::path::Path;

pub const MAX_ITEMS: usize = (1 << 24) - 1;
pub const MAX_KEYS: usize = 8;
const LOW: u64 = MAX_ITEMS as u64;
const UNIT: u64 = 1 << 24;
pub type Problem = &'static str;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Field(usize),
    Fixed(u16),
    Shift(usize, i32),
}
impl Key {
    pub fn get(self, row: &[i64]) -> u16 {
        match self {
            Self::Field(id) => row[id] as u16,
            Self::Fixed(k) => k,
            // The parser proves both endpoints, so this conversion is exact.
            Self::Shift(id, offset) => (row[id] + i64::from(offset)) as u16,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Write {
    pub at: usize,
    pub value: usize,
    pub when: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Series {
    pub name: String,
    pub max: u16,
    pub initial: Vec<u16>,
    pub keys: Vec<Key>,
    pub write: Option<Write>,
}
impl Series {
    // Decimal ASCII is the common path. Unusual whitespace and signed input
    // retain exactly the general Unicode parser's behaviour and diagnostics.
    fn decimal(&self, text: &str) -> Option<Vec<u16>> {
        let mut result = Vec::with_capacity((text.len() / 4).min(MAX_ITEMS));
        let mut word = 0u32;
        let mut started = false;
        for &byte in text.as_bytes() {
            let digit = byte.wrapping_sub(b'0');
            if digit < 10 {
                word = word * 10 + u32::from(digit);
                if word > u32::from(self.max) {
                    return None;
                }
                started = true;
            } else if byte.is_ascii_whitespace() {
                if started {
                    if result.len() == MAX_ITEMS {
                        return None;
                    }
                    result.push(word as u16);
                    word = 0;
                    started = false;
                }
            } else {
                return None;
            }
        }
        if started {
            if result.len() == MAX_ITEMS {
                return None;
            }
            result.push(word as u16);
        }
        (!result.is_empty()).then_some(result)
    }
    pub fn load(&self, path: Option<&str>) -> Result<Vec<u16>, String> {
        let Some(path) = path else {
            if self.initial.is_empty() {
                return Err("集合需要「初值」或 --base 数值文件".into());
            }
            return Ok(self.initial.clone());
        };
        let p = Path::new(path);
        let meta = p.metadata().map_err(|e| format!("读取初值失败，{e}"))?;
        if !meta.is_file() || meta.len() > 128 * 1024 * 1024 {
            return Err("初值文件须为 128 MiB 以内的普通文件".into());
        }
        let text = std::fs::read_to_string(p).map_err(|e| format!("读取初值失败，{e}"))?;
        if let Some(values) = self.decimal(text.trim_start_matches('\u{feff}')) {
            return Ok(values);
        }
        let mut values = Vec::new();
        for (i, s) in text
            .trim_start_matches('\u{feff}')
            .split_whitespace()
            .enumerate()
        {
            if i >= MAX_ITEMS {
                return Err("集合元素过多".into());
            }
            let v = s
                .parse::<u16>()
                .ok()
                .filter(|&v| v <= self.max)
                .ok_or_else(|| format!("第 {} 个集合元素必须在 0..{} 内", i + 1, self.max))?;
            values.push(v);
        }
        if values.is_empty() {
            return Err("初值文件为空".into());
        }
        Ok(values)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Policy {
    #[default]
    Auto,
    Scan,
    Delta,
    Tree,
    Bank,
    Reference,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prior {
    Normal,
    Early,
    Wait,
}
impl Prior {
    pub fn name(self) -> &'static str {
        match self {
            Self::Normal => "默认",
            Self::Early => "提前建索引",
            Self::Wait => "延后建索引",
        }
    }
    pub fn file(self, revision: &str, n: usize) -> String {
        format!("U3-PRIOR-1 {revision} {n} {}\n", self.name())
    }
    pub fn read(path: &str, revision: &str, n: usize) -> Result<Self, String> {
        let path = Path::new(path);
        let meta = path
            .metadata()
            .map_err(|e| format!("无法读取经验文件，{e}"))?;
        if !meta.is_file() || meta.len() > 256 {
            return Err("经验文件类型或大小有误".into());
        }
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        for p in [Self::Normal, Self::Early, Self::Wait] {
            if p.file(revision, n) == text {
                return Ok(p);
            }
        }
        Err("经验与源码版本、集合规模或格式不匹配，请移除 --advice 或重新学习".into())
    }
}
impl Policy {
    pub const TRIALS: [Self; 5] = [Self::Auto, Self::Scan, Self::Delta, Self::Tree, Self::Bank];
    pub fn tag(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Scan => "scan",
            Self::Delta => "delta",
            Self::Tree => "tree",
            Self::Bank => "bank",
            Self::Reference => "reference",
        }
    }
    pub fn profile(self, revision: &str, n: usize) -> String {
        format!("U3-COST-1 {revision} {n} {}\n", self.tag())
    }
    pub fn read(path: &str, revision: &str, n: usize) -> Result<Self, String> {
        let p = Path::new(path);
        let m = p.metadata().map_err(|e| format!("无法读取计时建议，{e}"))?;
        if !m.is_file() || m.len() > 256 {
            return Err("计时建议应为 256 字节以内的普通文件".into());
        }
        let raw = std::fs::read_to_string(p).map_err(|e| format!("读取计时建议失败，{e}"))?;
        Self::TRIALS
            .into_iter()
            .find(|&v| raw == v.profile(revision, n))
            .ok_or_else(|| "计时建议与源码版本、集合规模或格式不符".into())
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        Ok(match s {
            "auto" => Self::Auto,
            "scan" => Self::Scan,
            "delta" => Self::Delta,
            "tree" => Self::Tree,
            "bank" => Self::Bank,
            _ => return Err("计划限 auto、scan、delta、tree、bank".into()),
        })
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Observation {
    pub capped: i64,
    pub reached: i64,
    pub total: i64,
    pub len: i64,
}
#[derive(Clone, Copy, Debug)]
struct Change {
    at: usize,
    before: u16,
    after: u16,
}
impl Observation {
    #[inline(always)]
    fn correct(mut self, key: u16, change: Option<Change>) -> Self {
        if let Some(Change { before, after, .. }) = change {
            self.capped += i64::from(after.min(key)) - i64::from(before.min(key));
            self.reached += i64::from(after >= key) - i64::from(before >= key);
            self.total += i64::from(after) - i64::from(before);
        }
        self
    }
}

// Separate definition on the full provisional input, used by verify.
fn reference(data: &[u16], k: u16, change: Option<Change>) -> Observation {
    let mut r = Observation::default();
    for (i, &v) in data.iter().enumerate() {
        let v = match change {
            Some(c) if c.at == i => c.after,
            _ => v,
        };
        r.len += 1;
        r.total += i64::from(v);
        if v < k {
            r.capped += i64::from(v)
        } else {
            r.reached += 1;
            r.capped += i64::from(k)
        }
    }
    r
}
// At a plan change, make a full second pass using the complementary
// identity sum(min(v,k)) = sum(v) - sum(max(v-k,0)). Splitting around the
// pending position avoids a per-element conditional or any speculative write.
fn crosscheck(data: &[u16], k: u16, change: Option<Change>) -> Observation {
    let (mut total, mut below, mut excess) = (0i64, 0i64, 0i64);
    let mut visit = |slice: &[u16]| {
        for xs in slice.chunks(32768) {
            let (mut s, mut less, mut extra) = (0u32, 0u32, 0u32);
            for &x in xs {
                s = s.wrapping_add(u32::from(x));
                less = less.wrapping_add(u32::from(x < k));
                extra = extra.wrapping_add(u32::from(x.saturating_sub(k)));
            }
            total += i64::from(s);
            below += i64::from(less);
            excess += i64::from(extra);
        }
    };
    if let Some(edit) = change {
        visit(&data[..edit.at]);
        visit(std::slice::from_ref(&edit.after));
        visit(&data[edit.at + 1..]);
    } else {
        visit(data)
    }
    let len = data.len() as i64;
    Observation {
        total,
        len,
        capped: total - excess,
        reached: len - below,
    }
}
#[inline]
fn scan(data: &[u16], k: u16) -> Observation {
    // Chunks bound each u32 sum even for 65,535 copies of 65,535.
    let mut r = Observation {
        len: data.len() as i64,
        ..Observation::default()
    };
    for section in data.chunks(65535) {
        let (mut cap, mut n, mut total) = (0u32, 0u32, 0u32);
        for &x in section {
            cap = cap.wrapping_add(x.min(k) as u32);
            n = n.wrapping_add((x >= k) as u32);
            total = total.wrapping_add(x as u32);
        }
        r.total += i64::from(total);
        r.capped += i64::from(cap);
        r.reached += i64::from(n);
    }
    r
}

// A declaration with max <=8191 and <=2^24-1 elements permits 8 rows per
// u16 lane (8*8191=65528) and <=2^19 terms per widened u32 lane.
// The checked conversion to i64 is made before summing across lanes. This
// regular loop is vectorizable by LLVM, with a portable scalar tail.
#[inline(never)]
fn narrow_scan(values: &[u16], k: u16) -> Observation {
    const W: usize = 32;
    let (mut all, mut high, mut used) = ([0u32; W], [0u32; W], [0u32; W]);
    let (rows, rem) = values.as_chunks::<W>();
    let (groups, end) = rows.as_chunks::<8>();
    for group in groups {
        let (mut sum, mut rank, mut cap) = ([0u16; W], [0u16; W], [0u16; W]);
        for row in group {
            for i in 0..W {
                sum[i] = sum[i].wrapping_add(row[i]);
                rank[i] = rank[i].wrapping_add(u16::from(row[i] >= k));
                cap[i] = cap[i].wrapping_add(row[i].min(k));
            }
        }
        for i in 0..W {
            all[i] = all[i].wrapping_add(u32::from(sum[i]));
            high[i] = high[i].wrapping_add(u32::from(rank[i]));
            used[i] = used[i].wrapping_add(u32::from(cap[i]));
        }
    }
    let sum = |v: [u32; W]| v.into_iter().map(i64::from).sum::<i64>();
    let mut r = Observation {
        total: sum(all),
        reached: sum(high),
        capped: sum(used),
        len: values.len() as i64,
    };
    for &v in end.as_flattened().iter().chain(rem) {
        r.total += i64::from(v);
        r.reached += i64::from(v >= k);
        r.capped += i64::from(v.min(k));
    }
    r
}
// Low 24 bits hold the population, upper 40 bits the sum. For n<=2^24-1
// and value<=65535 both fit exactly. Every addition combines disjoint groups.
// A replacement subtracts its old member before introducing the new member.
#[inline(always)]
fn packed(v: u16) -> u64 {
    u64::from(v) * UNIT + 1
}
#[inline(always)]
fn lowbit(x: usize) -> usize {
    x & x.wrapping_neg()
}

struct Index {
    cells: Vec<u64>,
    immutable: bool,
    total: i64,
}
impl Index {
    fn build(a: &[u16], limit: u16, immutable: bool) -> Self {
        let mut cells = vec![0u64; limit as usize + 2];
        let mut total = 0i64;
        if a.len() >= cells.len() * 2 {
            for &v in a {
                let f = &mut cells[usize::from(v) + 1];
                *f = f.wrapping_add(1);
            }
            for (v, f) in cells[1..].iter_mut().enumerate() {
                // Both the 24-bit count and 40-bit weighted total fit.
                *f = f.wrapping_mul(packed(v as u16));
                total += (*f >> 24) as i64;
            }
        } else {
            for &v in a {
                cells[usize::from(v) + 1] += packed(v);
                total += i64::from(v);
            }
        }
        if immutable {
            for i in 1..cells.len() {
                cells[i] += cells[i - 1];
            }
        } else {
            for i in 1..cells.len() {
                let j = i + lowbit(i);
                if j < cells.len() {
                    cells[j] += cells[i];
                }
            }
        }
        Self {
            cells,
            immutable,
            total,
        }
    }
    #[inline]
    fn eval(&self, k: u16, len: usize) -> Observation {
        // Prefix over values strictly below k, including k=0 and k>max.
        let mut i = (k as usize).min(self.cells.len() - 1);
        let below = if self.immutable {
            self.cells[i]
        } else {
            let mut p = 0;
            while i != 0 {
                p += self.cells[i];
                i &= i - 1;
            }
            p
        };
        let reached = len as i64 - (below & LOW) as i64;
        Observation {
            len: len as i64,
            total: self.total,
            reached,
            capped: (below >> 24) as i64 + reached * i64::from(k),
        }
    }
    #[inline]
    fn change(&mut self, c: Change) {
        debug_assert!(!self.immutable);
        let mut i = c.before as usize + 1;
        while i < self.cells.len() {
            self.cells[i] -= packed(c.before);
            i += lowbit(i);
        }
        let mut j = c.after as usize + 1;
        while j < self.cells.len() {
            self.cells[j] += packed(c.after);
            j += lowbit(j);
        }
        self.total += i64::from(c.after) - i64::from(c.before);
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    pub queries: u64,
    pub scans: u64,
    pub visits: u64,
    pub hits: u64,
    pub builds: u64,
    pub indexed: u64,
    pub writes: u64,
    pub stops: u64,
    pub declined: u64,
    pub promotions: u64,
    pub releases: u64,
    pub audits: u64,
    pub fallbacks: u64,
    pub early: u64,
    pub decisions: u64,
    pub witnesses: u64,
    pub peak_bytes: usize,
}
impl Counts {
    pub fn display(&self) -> String {
        format!(
            "集算 · 查询 {} · 复用 {} · 整扫 {} · 访项 {} · 建表 {} · 索引查询 {} · 提交 {} · 放弃修改 {} · 清理 {} · 升级 {} · 释放 {} · 校验 {} · 回退 {} · 索引峰值 {} 字节 · 短判 {} · 另查前缀 {} 项 · 直接判定 {}",
            self.queries,
            self.hits,
            self.scans,
            self.visits,
            self.builds,
            self.indexed,
            self.writes,
            self.declined,
            self.stops,
            self.promotions,
            self.releases,
            self.audits,
            self.fallbacks,
            self.peak_bytes,
            self.early,
            self.witnesses,
            self.decisions
        )
    }
}

pub struct Store {
    data: Vec<u16>,
    max: u16,
    editable: bool,
    policy: Policy,
    failed: bool,
    last: Option<(u16, Observation)>,
    alternate: Option<(u16, Observation)>,
    dirty: bool,
    release_after: usize,
    bank: [Option<(u16, Observation)>; 4],
    victim: usize,
    tree: Option<Index>,
    pending: Option<Change>,
    most_recent: Option<(u16, Observation)>,
    pub(crate) facts: [Observation; MAX_KEYS],
    recent_keys: [u16; MAX_KEYS],
    misses: usize,
    stable: usize,
    resume_at: u64,
    audit_every: u64,
    pub counts: Counts,
}
impl Store {
    #[inline]
    fn collect_at(&self, k: u16) -> Observation {
        if self.max <= 8191 && self.data.len() >= 256 {
            narrow_scan(&self.data, k)
        } else {
            scan(&self.data, k)
        }
    }
    pub fn start_with(&mut self, prior: Prior) {
        debug_assert!(self.counts.queries == 0 && self.policy == Policy::Auto);
        match prior {
            Prior::Normal => (),
            Prior::Early => self.misses = (2 * (self.max as usize + 1)).div_ceil(self.data.len()),
            Prior::Wait => self.resume_at = 9,
        }
    }
    pub fn new(
        data: Vec<u16>,
        max: u16,
        editable: bool,
        policy: Policy,
        audit_every: u64,
    ) -> Result<Self, Problem> {
        if data.is_empty() || data.len() > MAX_ITEMS || data.iter().any(|&x| x > max) {
            return Err("初始集合为空、过大或含有越界值");
        }
        Ok(Self::trusted(data, max, editable, policy, audit_every))
    }
    // Internal entry for the benchmark and host that have already validated
    // the exact same input. No structures have been built yet.
    pub(crate) fn trusted(
        data: Vec<u16>,
        max: u16,
        editable: bool,
        policy: Policy,
        audit_every: u64,
    ) -> Self {
        Self {
            release_after: (data.len() / 48).max(64),
            data,
            max,
            editable,
            policy,
            failed: false,
            last: None,
            alternate: None,
            dirty: false,
            bank: [None; 4],
            victim: 0,
            tree: None,
            pending: None,
            facts: [Observation::default(); MAX_KEYS],
            recent_keys: [0; MAX_KEYS],
            most_recent: None,
            misses: 0,
            stable: 0,
            resume_at: 0,
            audit_every,
            counts: Counts::default(),
        }
    }
    pub fn values(&self) -> &[u16] {
        &self.data
    }
    pub fn route(&self) -> &'static str {
        if self.failed {
            return "保守重算";
        }
        if matches!(self.policy, Policy::Scan | Policy::Reference) {
            return "全量";
        }
        if let Some(t) = &self.tree {
            return if t.immutable {
                "静态前缀"
            } else {
                "动态索引"
            };
        }
        if self.policy == Policy::Bank && self.bank[0].is_some() {
            return "四阈值复用";
        }
        if self.last.is_some() {
            "单点增量"
        } else {
            "待计算"
        }
    }
    #[inline]
    pub(crate) fn propose(&mut self, at: i64, amount: i64) -> Result<(), Problem> {
        if !self.editable {
            return Err("只读集合不允许变更");
        }
        let i = usize::try_from(at)
            .ok()
            .and_then(|x| x.checked_sub(1))
            .ok_or("集合下标从 1 开始")?;
        let before = *self.data.get(i).ok_or("变更下标超出当前集合")?;
        let after = u16::try_from(amount)
            .ok()
            .filter(|&v| v <= self.max)
            .ok_or("变更值超出集合范围")?;
        if before != after {
            self.pending = Some(Change {
                at: i,
                before,
                after,
            });
        }
        Ok(())
    }
    fn promote(&mut self) {
        self.alternate = None;
        let index = Index::build(&self.data, self.max, !self.editable);
        self.counts.peak_bytes = self.counts.peak_bytes.max(index.cells.len() * 8);
        self.tree = Some(index);
        self.counts.visits += self.data.len() as u64;
        self.counts.builds += 1;
        self.counts.promotions += 1;
        self.misses = 0;
        self.stable = 0;
    }
    fn should_index(&self) -> bool {
        self.policy == Policy::Tree
            || (self.policy == Policy::Auto
                && self.data.len() >= 32
                && self.counts.queries >= self.resume_at
                && self.misses > (2 * (self.max as usize + 1)).div_ceil(self.data.len()))
    }
    fn audit(&mut self, k: u16, actual: Observation) -> Observation {
        let expected = crosscheck(&self.data, k, self.pending);
        self.counts.audits += 1;
        self.counts.visits += self.data.len() as u64;
        if expected != actual {
            self.counts.fallbacks += 1;
            self.failed = true;
            self.tree = None;
            self.last = None;
            self.alternate = None;
            self.bank = [None; 4];
        }
        expected
    }
    #[inline]
    pub(crate) fn probe(&mut self, slot: usize, k: u16) {
        self.measure::<false, false>(slot, k);
    }
    // Generated only for one common group. Keep the steady-state lookup small,
    // with promotions, audits and recovery in the ordinary path below.
    #[allow(dead_code)]
    #[inline(always)]
    pub(crate) fn single<const READ_ONLY: bool>(&mut self, k: u16) -> Observation {
        if self.audit_every == 0
            && let Some((old, prev)) = self.last
        {
            let edit = if READ_ONLY { None } else { self.pending };
            if k == old
                && (self.stable + 1 < self.release_after
                    || edit.is_none()
                    || self.tree.is_none()
                    || self.policy != Policy::Auto)
            {
                self.counts.queries += 1;
                self.counts.hits += 1;
                self.stable += 1;
                if self.stable >= 8 {
                    self.misses = 0;
                }
                let r = prev.correct(k, edit);
                if edit.is_some() {
                    self.last = Some((k, r));
                }
                return r;
            }
            if k != old
                && let Some(tree) = &self.tree
            {
                self.stable = 0;
                self.misses += 1;
                self.counts.queries += 1;
                self.counts.indexed += 1;
                let r = tree.eval(k, self.data.len()).correct(k, edit);
                self.last = Some((k, r));
                return r;
            }
            if k != old && self.policy == Policy::Auto && self.data.len() >= 256 {
                if let Some((other, seen)) = self.alternate
                    && other == k
                {
                    self.counts.queries += 1;
                    self.counts.hits += 1;
                    self.stable = 0;
                    self.alternate = Some((old, prev));
                    let r = seen.correct(k, edit);
                    self.last = Some((k, r));
                    return r;
                }
                self.alternate = Some((old, prev));
            }
            if k != old && self.data.len() < 32 && self.policy == Policy::Auto {
                self.stable = 0;
                self.misses += 1;
                self.counts.queries += 1;
                self.counts.scans += 1;
                self.counts.visits += self.data.len() as u64;
                let r = scan(&self.data, k).correct(k, edit);
                self.last = Some((k, r));
                return r;
            }
        }
        self.measure::<true, READ_ONLY>(0, k)
    }
    #[inline(never)]
    pub(crate) fn measure<const ONE: bool, const READ_ONLY: bool>(
        &mut self,
        slot: usize,
        k: u16,
    ) -> Observation {
        self.counts.queries += 1;
        let edit = if READ_ONLY { None } else { self.pending };
        let mut audit =
            self.audit_every != 0 && self.counts.queries.is_multiple_of(self.audit_every);
        let mut observed = if self.failed || self.policy == Policy::Reference {
            self.counts.scans += 1;
            self.counts.visits += self.data.len() as u64;
            reference(&self.data, k, self.pending)
        } else if self.policy == Policy::Scan {
            self.counts.scans += 1;
            self.counts.visits += self.data.len() as u64;
            self.collect_at(k).correct(k, edit)
        } else if self.policy == Policy::Bank {
            let found = self.bank.iter().flatten().find(|(v, _)| *v == k).copied();
            let base = if let Some((_, r)) = found {
                self.counts.hits += 1;
                r
            } else {
                self.counts.scans += 1;
                self.counts.visits += self.data.len() as u64;
                let r = self.collect_at(k);
                self.bank[self.victim] = Some((k, r));
                self.victim = (self.victim + 1) % self.bank.len();
                r
            };
            base.correct(k, edit)
        } else if let Some((old, r)) = self.last
            && old == k
        {
            self.counts.hits += 1;
            self.stable += 1;
            if self.stable >= 8 {
                self.misses = 0;
            }
            if self.policy == Policy::Auto
                && self.tree.is_some()
                && self.stable >= self.release_after
                && edit.is_some()
            {
                self.tree = None;
                self.counts.releases += 1;
                audit = true;
            }
            r.correct(k, edit)
        } else {
            self.stable = 0;
            self.misses += 1;
            if self.tree.is_none() && self.should_index() {
                self.promote();
                audit = true;
            }
            let r = if let Some(tree) = &self.tree {
                self.counts.indexed += 1;
                tree.eval(k, self.data.len())
            } else {
                self.counts.scans += 1;
                self.counts.visits += self.data.len() as u64;
                self.collect_at(k)
            };
            r.correct(k, edit)
        };
        if audit && !self.failed && self.policy != Policy::Reference {
            observed = self.audit(k, observed);
            if self.failed {
                // No other measurement from this candidate may survive a mismatch.
                for i in 0..slot {
                    self.facts[i] = reference(&self.data, self.recent_keys[i], self.pending);
                    self.counts.visits += self.data.len() as u64;
                    self.counts.scans += 1;
                }
            }
        }
        if ONE {
            // There is no subsequent probe before accept or reject. Rejection
            // discards the provisional last value along with every other view.
            if !self.failed && matches!(self.policy, Policy::Auto | Policy::Delta | Policy::Tree) {
                self.last = Some((k, observed));
            }
        } else {
            self.dirty = true;
            self.recent_keys[slot] = k;
            self.facts[slot] = observed;
            self.most_recent = Some((k, observed));
        }
        observed
    }
    // The caller has already validated the change. For a non-negative
    // aggregate, one member or any prefix is a lower bound. Use the proposed
    // value at its actual position, never count the old value as well.
    #[inline(always)]
    pub(crate) fn exceeds(&mut self, k: u16, limit: i64) -> bool {
        let result = self.witness(k, limit);
        self.counts.early += u64::from(result);
        result
    }
    #[inline]
    pub(crate) fn covers(&mut self, k: u16, goal: i64) -> bool {
        if !self.failed
            && self.audit_every == 0
            && !matches!(self.policy, Policy::Scan | Policy::Reference)
        {
            let too_large = goal > i64::from(k.min(self.max)) * self.data.len() as i64;
            if too_large || goal <= 0 || self.witness(k, goal - 1) {
                self.counts.decisions += 1;
                // No full observation was made. Bring the one-entry cache up
                // to date if this receipt commits. A later failure clears it.
                if let Some((key, seen)) = self.last
                    && self.pending.is_some()
                {
                    self.last = Some((key, seen.correct(key, self.pending)));
                }
                return !too_large;
            }
        }
        self.single::<false>(k).capped >= goal
    }
    #[inline(always)]
    fn witness(&mut self, k: u16, limit: i64) -> bool {
        if limit >= 16 * i64::from(k.min(self.max))
            || self.failed
            || self.audit_every != 0
            || matches!(self.policy, Policy::Scan | Policy::Reference)
        {
            return false;
        }
        if self
            .pending
            .is_some_and(|c| i64::from(c.after.min(k)) > limit)
        {
            return true;
        }
        let mut total = 0;
        for (i, &v) in self.data.iter().take(16).enumerate() {
            let item = match self.pending {
                Some(c) if i == c.at => c.after,
                _ => v,
            };
            total += i64::from(item.min(k));
            self.counts.witnesses += 1;
            if total > limit {
                return true;
            }
        }
        false
    }
    pub(crate) fn begin(&mut self, spec: &Series, row: &[i64]) -> Result<(), Problem> {
        if let Some(w) = spec.write
            && row[w.when] != 0
        {
            self.propose(row[w.at], row[w.value])?;
        }
        Ok(())
    }
    pub(crate) fn observe(&mut self, spec: &Series, row: &[i64]) {
        if let [k] = spec.keys.as_slice() {
            self.facts[0] = self.single::<false>(k.get(row));
            self.dirty = true;
            return;
        }
        if spec.keys.is_empty() {
            self.dirty = true;
            self.facts[0] = Observation {
                len: self.data.len() as i64,
                ..Default::default()
            };
        }
        for (slot, key) in spec.keys.iter().enumerate() {
            self.probe(slot, key.get(row));
        }
    }
    #[inline]
    pub(crate) fn accept(&mut self) {
        if let Some(c) = self.pending.take() {
            if let Some(tree) = self.tree.as_mut() {
                tree.change(c);
            }
            if self.policy == Policy::Bank {
                for (k, r) in self.bank.iter_mut().flatten() {
                    *r = r.correct(*k, Some(c));
                }
            }
            if let Some((key, r)) = &mut self.alternate {
                *r = r.correct(*key, Some(c));
            }
            self.data[c.at] = c.after;
            self.counts.writes += 1;
        }
        if self.most_recent.is_some()
            && !self.failed
            && matches!(self.policy, Policy::Auto | Policy::Delta | Policy::Tree)
        {
            self.last = self.most_recent.take();
        } else {
            self.most_recent = None;
        }
    }
    #[inline(always)]
    pub(crate) fn reject(&mut self) {
        self.counts.stops += 1;
        // Only the cooldown survives, no response, threshold or input value.
        self.resume_at = self.counts.queries.saturating_add(9);
        self.counts.declined += u64::from(self.pending.take().is_some());
        self.last = None;
        self.alternate = None;
        if self.policy == Policy::Bank {
            self.bank = [None; 4];
            self.victim = 0;
        }
        self.tree = None;
        self.most_recent = None;
        if self.dirty {
            self.facts = [Observation::default(); MAX_KEYS];
            self.recent_keys = [0; MAX_KEYS];
            self.dirty = false;
        }
        self.misses = 0;
        self.stable = 0;
    }
}

#[cfg(test)]
mod test_feedback {
    use super::*;
    #[test]
    fn narrow_has_no_overflow_at_both_limits_or_the_tail() {
        let ceiling = vec![8191; MAX_ITEMS];
        for n in [1, 31, 32, 255, 256, 257, 511, 513, 65532, 131073, MAX_ITEMS] {
            let slice = &ceiling[..n];
            for k in [0u16, 8190, 8191, 8192, 65535] {
                let n = n as i64;
                let got = narrow_scan(slice, k);
                assert_eq!(
                    got,
                    Observation {
                        total: n * 8191,
                        len: n,
                        capped: n * i64::from(k.min(8191)),
                        reached: n * i64::from(k <= 8191)
                    }
                )
            }
        }
        let wide = Store::new(vec![8192; 512], 8192, false, Policy::Auto, 0).unwrap();
        assert_eq!(wide.collect_at(9000).capped, 512 * 8192);
    }
    #[test]
    fn a_bad_derived_value_disables_the_plan_and_repairs_this_entire_event() {
        let mut a = Store::new(vec![3, 4, 1, 0], 4, true, Policy::Tree, 2).unwrap();
        a.probe(0, 2);
        a.accept();
        // Synthetic test fault, confined to this unit test. No public injection path.
        a.last.as_mut().unwrap().1.total += 99;
        a.tree.as_mut().unwrap().total += 73;
        a.counts.queries = 2;
        a.propose(4, 3).unwrap();
        a.probe(0, 2);
        a.probe(1, 3);
        assert_eq!(a.counts.fallbacks, 1);
        assert_eq!(a.route(), "保守重算");
        assert_eq!(
            a.facts[0],
            Observation {
                capped: 7,
                reached: 3,
                total: 11,
                len: 4
            }
        );
        assert_eq!(
            a.facts[1],
            Observation {
                capped: 10,
                reached: 3,
                total: 11,
                len: 4
            }
        );
        a.reject();
        assert_eq!(a.values(), &[3, 4, 1, 0]);
        assert_eq!(a.route(), "保守重算");
        a.probe(0, 2);
        assert_eq!(a.facts[0].total, 8);
    }
    #[test]
    fn packed_range_and_tail_values() {
        let data = vec![65535; 131073];
        for k in [0, 1, 65000, 65535] {
            let expected = reference(&data, k, None);
            assert_eq!(scan(&data, k), expected);
            for immutable in [true, false] {
                let tree = Index::build(&data, 65535, immutable);
                assert_eq!(tree.eval(k, data.len()), expected);
            }
        }
        assert_eq!(
            packed(65535).checked_mul(MAX_ITEMS as u64).unwrap() & LOW,
            LOW
        );
    }
}
