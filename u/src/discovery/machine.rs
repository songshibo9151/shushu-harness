//! Shared interpreter / native executor. This file is also embedded by the
//! code generator. The host validates event domains before calling it.
use super::runtime::{Fault, ResultV};

pub trait Formula<const N: usize> {
    fn enabled(&self) -> bool {
        true
    }
    fn scale(&self) -> i64;
    fn nonnegative_tail(&self) -> bool {
        false
    }
    fn upper_rate(&self, _k: u16) -> Option<i64> {
        None
    }
    fn has_ceiling(&self) -> bool {
        false
    }
    fn support(&self) -> bool {
        false
    }
    fn curve(&self) -> Option<u16> {
        None
    }
    fn point(&self, data: &[u16], k: u16) -> Result<(i64, i64), Fault> {
        let now = self.direct(data, k)?;
        let prev = self.direct(data, k.saturating_sub(1))?;
        Ok((now, now - prev))
    }
    fn ceiling(&self, _x: u16) -> i64 {
        0
    }
    fn ceiling_sum(&self, data: &[u16]) -> i64 {
        data.iter().map(|&x| self.ceiling(x)).sum()
    }
    fn exact(&self) -> bool;
    fn cap_max(&self) -> Option<u16> {
        None
    }
    fn item(&self, x: u16, k: u16) -> ResultV;
    fn feature(&self, x: u16) -> [i64; N];
    fn coeff(&self, k: u16) -> [i64; N];
    // [residual min, residual max, scaled item min, scaled item max]
    fn bounds(&self, k: u16) -> [i64; 4];
    #[inline]
    fn summarize(&self, data: &[u16]) -> [i64; N] {
        let mut a = [0; N];
        for &v in data {
            for (s, w) in a.iter_mut().zip(self.feature(v)) {
                *s += w
            }
        }
        a
    }
    fn direct(&self, data: &[u16], k: u16) -> ResultV {
        let mut sum = 0i64;
        for &v in data {
            sum = sum.checked_add(self.item(v, k)?).ok_or("逐项求和溢出")?;
        }
        Ok(sum)
    }
}

// Optional exact fallback for the built-in min. Packed fields cannot carry:
// count < 2^24 and 0 <= total <= (2^24-1)*65535 < 2^40.
struct Histogram {
    counts: Vec<u32>,
    blocks: Vec<u64>,
}
impl Histogram {
    const WIDTH: usize = 64;
    fn new(a: &[u16], max: u16) -> Self {
        let mut counts = vec![0u32; max as usize + 1];
        for &v in a {
            counts[v as usize] = counts[v as usize].wrapping_add(1)
        }
        let mut blocks = vec![0; counts.len().div_ceil(Self::WIDTH)];
        for (v, &f) in counts.iter().enumerate() {
            blocks[v / Self::WIDTH] += Self::packed(v) * u64::from(f)
        }
        Self { counts, blocks }
    }
    #[inline]
    fn packed(x: usize) -> u64 {
        1 + ((x as u64) << 24)
    }
    #[inline]
    fn replace(&mut self, from: u16, to: u16) {
        let (x, y) = (from as usize, to as usize);
        self.counts[x] -= 1;
        self.counts[y] += 1;
        self.blocks[x / Self::WIDTH] -= Self::packed(x);
        self.blocks[y / Self::WIDTH] += Self::packed(y);
    }
    fn capped(&self, k: u16, n: i64) -> (i64, i64) {
        let stop = (k as usize).min(self.counts.len());
        let pages = stop / Self::WIDTH;
        let mut packed = 0;
        for &x in &self.blocks[..pages] {
            packed += x
        }
        for (v, &freq) in self
            .counts
            .iter()
            .enumerate()
            .take(stop)
            .skip(pages * Self::WIDTH)
        {
            packed += Self::packed(v) * u64::from(freq)
        }
        let ge = n - ((packed & 0xff_ffff) as i64);
        (
            (packed >> 24) as i64 + ge * i64::from(k),
            if k == 0 { 0 } else { ge },
        )
    }
}
#[derive(Default, Clone, Copy, Debug)]
pub struct Stats {
    pub read: u64,
    pub extra: u64,
    pub anchors: u64,
    pub resolved: u64,
    pub direct: u64,
    pub index: u64,
    pub clears: u64,
    pub hits: u64,
}
impl Stats {
    pub fn show(&self) {
        eprintln!(
            "派生 · 摘要读取 {} 项 · 补充上界读取 {} 项 · 证明判定 {} 次（含曲线 {} 次） · 精确求值 {} 次 · 索引查询 {} 次 · 摘要复用 {} 次 · 清除 {} 次",
            self.read,
            self.extra,
            self.resolved,
            self.anchors,
            self.direct,
            self.index,
            self.hits,
            self.clears
        )
    }
}
#[derive(Clone, Copy)]
struct Summary {
    total: i64,
    high: u16,
    positive: i64,
}
impl Summary {
    fn observed(data: &[u16]) -> Self {
        let mut out = Self {
            total: 0,
            high: 0,
            positive: 0,
        };
        for part in data.chunks(65536) {
            let (mut total, mut positive, mut high) = (0u32, 0u32, 0u16);
            for &x in part {
                total = total.wrapping_add(u32::from(x));
                positive = positive.wrapping_add(u32::from(x != 0));
                high = high.max(x);
            }
            out.total += i64::from(total);
            out.positive += i64::from(positive);
            out.high = out.high.max(high)
        }
        out
    }
}
// The checker certifies f(x,0)=0, f(x,K)=x and nonnegative, nonincreasing
// first differences. Their sum has the same property. Chords bound it below,
// a supporting line bounds it above. Each product is at most 2^24*2^16*2^16.
#[derive(Clone, Copy)]
struct Point {
    k: u16,
    amount: i64,
    slope: i64,
}
impl Point {
    fn decide(self, t: u16, goal: i64, end: u16, total: i64) -> Option<bool> {
        let (t, k, end) = (i64::from(t), i64::from(self.k), i64::from(end));
        if self.amount + (t - k) * self.slope < goal {
            return Some(false);
        }
        if t == k
            || (t < k && t * self.amount >= goal * k)
            || (t > k && self.amount * (end - t) + total * (t - k) >= goal * (end - k))
        {
            return Some(true);
        }
        None
    }
}
pub struct Machine<F, const N: usize> {
    f: F,
    data: Vec<u16>,
    read: usize,
    memo: [i64; N],
    ceiling: Option<Summary>,
    points: [Option<Point>; 2],
    pending: Option<(usize, u16)>,
    misses: u8,
    index: Option<Histogram>,
    pub stats: Stats,
}
impl<F: Formula<N>, const N: usize> Machine<F, N> {
    pub fn new(f: F, data: Vec<u16>) -> Self {
        Self {
            f,
            data,
            read: 0,
            memo: [0; N],
            ceiling: None,
            points: [None; 2],
            pending: None,
            misses: 0,
            index: None,
            stats: Stats::default(),
        }
    }
    pub fn values(&self) -> &[u16] {
        &self.data
    }
    // A transaction has at most one tentative edit. Undo is local and no
    // reference to provisional data escapes the event.
    #[inline(always)]
    pub fn propose(&mut self, at: i64, val: i64, max: u16) -> Result<(), Fault> {
        let i = usize::try_from(at)
            .ok()
            .and_then(|n| n.checked_sub(1))
            .ok_or("集合下标从 1 开始")?;
        let place = self.data.get_mut(i).ok_or("变更下标超出当前集合")?;
        let next = u16::try_from(val)
            .ok()
            .filter(|&v| v <= max)
            .ok_or("变更值超出集合范围")?;
        let old = *place;
        if old != next {
            self.pending = Some((i, old));
            *place = next;
            if i < self.read {
                let gone = self.f.feature(old);
                let add = self.f.feature(next);
                for j in 0..N {
                    self.memo[j] = self.memo[j].wrapping_sub(gone[j]).wrapping_add(add[j]);
                }
            }
            if self.index.is_some() || self.ceiling.is_some() {
                self.correct_secondary(old, next)?
            }
        }
        Ok(())
    }
    #[inline(never)]
    fn correct_secondary(&mut self, old: u16, next: u16) -> Result<(), Fault> {
        if let Some(tree) = self.index.as_mut() {
            tree.replace(old, next)
        }
        if let Some(t) = &mut self.ceiling {
            t.total -= self.f.ceiling(old);
            t.total += self.f.ceiling(next);
            if self.f.support() {
                t.positive += i64::from(next > 0) - i64::from(old > 0);
                // Keeping a possibly stale upper bound is conservative.
                t.high = t.high.max(next);
            }
            if self.f.curve().is_some() {
                for p in self.points.iter_mut().flatten() {
                    let k = p.k;
                    let prev = k.saturating_sub(1);
                    let delta = self.f.item(next, k)? - self.f.item(old, k)?;
                    p.amount += delta;
                    p.slope += delta - (self.f.item(next, prev)? - self.f.item(old, prev)?);
                }
            }
        }
        Ok(())
    }
    #[inline(always)]
    pub fn finish(&mut self, ok: bool) {
        if !ok {
            if let Some((i, old)) = self.pending {
                self.data[i] = old
            }
            self.memo = [0; N];
            self.read = 0;
            self.index = None;
            self.ceiling = None;
            self.points = [None; 2];
            self.misses = 0;
            self.stats.clears += 1;
        }
        self.pending = None;
    }
    #[inline]
    fn extend(&mut self, end: usize) {
        for (a, part) in self
            .memo
            .iter_mut()
            .zip(self.f.summarize(&self.data[self.read..end]))
        {
            *a += part
        }
        self.stats.read += (end - self.read) as u64;
        self.read = end;
    }
    #[inline]
    fn dot(&self, a: [i64; N]) -> i64 {
        // In the optimized branch the verified triangle bound covers every
        // partial dot product. The unverified interpreter never takes it.
        self.memo
            .iter()
            .zip(a)
            .fold(0i64, |s, (&b, x)| s.wrapping_add(b.wrapping_mul(x)))
    }
    #[inline(always)]
    pub fn fold(&mut self, k: u16, threshold: Option<i64>) -> ResultV {
        let n = self.data.len();
        let answer = |s: i64| threshold.map_or(s, |t| i64::from(s >= t));
        if !self.f.enabled() {
            self.stats.direct += 1;
            return self.f.direct(&self.data, k).map(answer);
        }
        let d = self.f.scale();
        if self.f.exact() {
            if self.read < n {
                self.extend(n)
            } else {
                self.stats.hits += 1
            }
            return Ok(answer(self.dot(self.f.coeff(k)) / d));
        }
        let goal = threshold.ok_or("数值输出不允许残差")?;
        let required = goal.wrapping_mul(d);
        if self.f.nonnegative_tail() && self.dot(self.f.coeff(k)) >= required {
            self.misses = 0;
            self.stats.resolved += 1;
            self.stats.hits += u64::from(self.read > 0);
            return Ok(1);
        }
        if self.f.nonnegative_tail()
            && let Some((i, _)) = self.pending
            && self.f.item(self.data[i], k)? >= goal
        {
            self.misses = 0;
            self.stats.resolved += 1;
            return Ok(1);
        }
        self.decide(k, goal, required)
    }
    #[inline(never)]
    fn decide(&mut self, k: u16, goal: i64, required: i64) -> ResultV {
        let n = self.data.len();
        let answer = |value| i64::from(value >= goal);
        let before = self.read;
        let [l, h, u, v] = self.f.bounds(k);
        if u * n as i64 >= required || v * (n as i64) < required {
            self.misses = 0;
            self.stats.resolved += 1;
            return Ok(i64::from(u * n as i64 >= required));
        }
        if !self.f.nonnegative_tail()
            && let Some((i, _)) = self.pending
            && u >= 0
            && self.f.item(self.data[i], k)? >= goal
        {
            self.misses = 0;
            self.stats.resolved += 1;
            return Ok(1);
        }
        let weights = self.f.coeff(k);
        if self.read == 0 && self.ceiling.is_none() && u >= 0 && required > 0 && v > 0 {
            // v*n >= required, hence the quotient is at most n. This is
            // just a choice of chunk size and has no bearing on validity.
            let first = (((required / v) as usize * 4 / 3) + 128).next_multiple_of(128);
            if !self.f.support() || first < n / 2 {
                self.extend(first.min(n));
            }
        }
        loop {
            let dot = self.dot(weights);
            let seen = self.read as i64;
            let unseen = (n - self.read) as i64;
            let lower = dot + seen * l + unseen * u;
            let mut upper = dot + seen * h + unseen * v;
            if let Some(rate) = self.f.upper_rate(k)
                && let Some(s) = self.memo.first()
            {
                upper = upper.min(*s * rate + unseen * v);
            }
            if lower >= required || upper < required {
                self.misses = 0;
                self.stats.resolved += 1;
                self.stats.hits += u64::from(self.read == before);
                return Ok(i64::from(lower >= required));
            }
            if self.read == n {
                break;
            }
            // Extrapolation is used only to schedule work. No prediction
            // is accepted as an answer. If the prefix is thin, inspect its
            // support before spending another pass on a weak feature.
            if self.f.support()
                && (self.ceiling.is_some()
                    || self.read == 0
                    || i128::from(lower) * (n as i128) < i128::from(required) * (self.read as i128))
            {
                break;
            }
            let next = if lower > 0 && u == 0 && l == 0 && self.read > 0 {
                let estimate = (i128::from(required) * (self.read as i128) / i128::from(lower))
                    .min(n as i128) as usize;
                (estimate + estimate / 32 + 128)
                    .max(self.read + 128)
                    .next_multiple_of(128)
            } else {
                (self.read * 2).max(256)
            };
            self.extend(n.min(next));
        }
        if self.f.has_ceiling() {
            let limit = *self.ceiling.get_or_insert_with(|| {
                self.stats.extra += n as u64;
                if self.f.support() {
                    Summary::observed(&self.data)
                } else {
                    Summary {
                        total: self.f.ceiling_sum(&self.data),
                        high: 0,
                        positive: 0,
                    }
                }
            });
            if limit.total < goal {
                self.misses = 0;
                self.stats.resolved += 1;
                return Ok(0);
            }
            if self.f.support() {
                let top = self.f.item(limit.high, k)?;
                if top * limit.positive < goal {
                    self.misses = 0;
                    self.stats.resolved += 1;
                    return Ok(0);
                }
                if limit.high > 0
                    && i128::from(top) * i128::from(limit.total)
                        >= i128::from(goal) * i128::from(limit.high)
                {
                    self.misses = 0;
                    self.stats.resolved += 1;
                    return Ok(1);
                }
            }
        }
        if let Some(end) = self.f.curve()
            && let Some(limit) = self.ceiling
        {
            for p in self.points.iter().flatten() {
                if let Some(answer) = p.decide(k, goal, end, limit.total) {
                    self.misses = 0;
                    self.stats.resolved += 1;
                    self.stats.anchors += 1;
                    return Ok(i64::from(answer));
                }
            }
        }
        // Only an inconclusive interval reaches here. The original exact sum
        // stays available for every U expression and every distribution.
        self.misses = self.misses.saturating_add(1);
        if let Some(max) = self.f.cap_max()
            && (self.index.is_some() || self.misses >= 3)
            && n > 4096
        {
            self.stats.index += 1;
            let tree = self
                .index
                .get_or_insert_with(|| Histogram::new(&self.data, max));
            return Ok(answer(tree.capped(k, n as i64).0));
        }
        self.stats.direct += 1;
        if self.f.curve().is_some() {
            let (amount, slope) = self.f.point(&self.data, k)?;
            self.points[1] = self.points[0];
            self.points[0] = Some(Point { k, amount, slope });
            return Ok(answer(amount));
        }
        self.f.direct(&self.data, k).map(answer)
    }
}
