// Online machine shared bit-for-bit by interpreted and native paths.
// Only the original U scalar changes. No access to future events or other sessions.
use super::{
    bounds::{Envelope, Prefix},
    index::{Layout, Tree},
    law::{self, Law},
    runtime::{Fault, ResultV},
};
const LOG: usize = 64;
#[derive(Clone, Copy)]
pub struct Basis<'a> {
    pub nx: usize,
    pub nk: usize,
    pub window: usize,
    pub cap: bool,
    pub poly: &'a [i64],
    pub offsets: &'a [u32],
    pub cells: &'a [(u16, i64)],
    pub lift: Option<Layout<'a>>,
}
impl Basis<'_> {
    #[inline]
    fn residual(&self, k: usize, freq: &[u32]) -> i128 {
        let range = self.offsets[k] as usize..self.offsets[k + 1] as usize;
        self.cells[range]
            .iter()
            .map(|&(x, c)| i128::from(c) * i128::from(freq[x as usize]))
            .sum()
    }
}
pub trait Formula {
    fn basis(&self) -> Basis<'_>;
    fn item(&self, x: u16, k: u16) -> i64;
    fn totals(&self, l: Layout<'_>, data: &[u16]) -> [i64; 6] {
        let mut totals = [0; 6];
        for &x in data {
            for (j, s) in totals.iter_mut().enumerate().take(l.rank) {
                *s += l.b[usize::from(x) * l.rank + j]
            }
        }
        totals
    }
}
#[derive(Default, Clone, Copy, Debug)]
pub struct Stats {
    pub reads: u64,
    pub bounds: u64,
    pub scans: u64,
    pub bins: u64,
    pub by_bins: u64,
    pub stored: u64,
    pub hits: u64,
    pub repairs: u64,
    pub fits: u64,
    pub fits_ok: u64,
    pub used: u64,
    pub maps: u64,
    pub lookups: u64,
    pub clears: u64,
    pub refused: u64,
    pub tangents: u64,
    pub supports: u64,
    pub trees: u64,
    pub indexed: u64,
    pub split: u64,
    pub chords: u64,
}
impl Stats {
    #[allow(dead_code)]
    pub fn show(&self) {
        eprintln!(
            "复用汇总 · 原数组读 {} 项 · 界限 {} · 直接求和 {} · 建频数 {} · 频数直算 {} · 入窗 {} · 同列复用 {} · 修补 {} · 提案 {} · 通过 {} · 规律应用 {} · 生成全表 {} · 查表 {} · 清除 {} · 拒用 {} · 建索引 {} · 索引求值 {} · 新切点 {} · 用切线 {} · 交错计数 {} · 用割线 {}",
            self.reads,
            self.bounds,
            self.scans,
            self.bins,
            self.by_bins,
            self.stored,
            self.hits,
            self.repairs,
            self.fits,
            self.fits_ok,
            self.used,
            self.maps,
            self.lookups,
            self.clears,
            self.refused,
            self.trees,
            self.indexed,
            self.tangents,
            self.supports,
            self.split,
            self.chords
        )
    }
}
#[derive(Clone, Copy, Debug, Default)]
struct Column {
    k: u16,
    sum: i64,
    stamp: u64,
}
#[derive(Default)]
struct Journal {
    // Exactly the last LOG successful edits, plus the current speculative
    // one until validation. At most two values, never whole input events.
    log: Vec<(u16, u16)>,
    version: u64,
}
impl Journal {
    fn append(&mut self, old: u16, to: u16) {
        let i = self.version as usize % LOG;
        if self.log.len() == i {
            self.log.push((old, to))
        } else {
            self.log[i] = (old, to)
        }
        self.version += 1;
    }
    #[inline]
    fn repair<M: Formula>(&self, m: &M, c: &mut Column, s: &mut Stats) -> Option<i64> {
        let age = self.version.checked_sub(c.stamp)?;
        if age > LOG as u64 {
            return None;
        }
        for j in c.stamp..self.version {
            let (old, new) = self.log[j as usize % LOG];
            c.sum -= m.item(old, c.k);
            c.sum += m.item(new, c.k);
        }
        s.repairs += age;
        c.stamp = self.version;
        Some(c.sum)
    }
}
#[derive(Default)]
struct Atlas {
    sums: Vec<i64>,
    stamp: u64,
}
#[derive(Default)]
struct Store {
    freq: Vec<u32>,
    columns: Vec<Column>,
    journal: Journal,
    atlas: Atlas,
    tree: Tree,
    laws: Vec<Law>,
    debt: usize,
    last_misses: usize,
    cooldown: usize,
    failed: Vec<u128>,
}
impl Store {
    #[inline(always)]
    fn update(&mut self, x: u16, y: u16, l: Option<Layout<'_>>) {
        if let Some(plan) = l
            && self.tree.active()
        {
            self.tree.update(plan, x.into(), y.into());
            return;
        }
        if !self.freq.is_empty() {
            self.freq[x as usize] -= 1;
            self.freq[y as usize] += 1;
        }
        if !self.columns.is_empty() || !self.atlas.sums.is_empty() {
            self.journal.append(x, y)
        }
    }
    // Current columns first. Only already materialized, still repairable
    // columns can be operands of a new translated law.
    fn get<M: Formula>(&mut self, m: &M, k: u16, s: &mut Stats) -> Option<i64> {
        let j = self.columns.iter().position(|c| c.k == k)?;
        let value = self.journal.repair(m, &mut self.columns[j], s)?;
        self.columns[..=j].rotate_right(1);
        Some(value)
    }
    fn remember(&mut self, k: u16, sum: i64, n: usize, s: &mut Stats) {
        let time = self.journal.version;
        self.columns
            .retain(|c| time - c.stamp <= LOG as u64 && c.k != k);
        if self.columns.len() == n {
            self.columns.pop();
        }
        self.columns.push(Column {
            k,
            sum,
            stamp: time,
        });
        self.columns.rotate_right(1);
        s.stored += 1;
    }
    #[inline]
    fn count(&mut self, nx: usize, a: &[u16], s: &mut Stats) {
        self.freq.resize(nx, 0);
        let (groups, tail) = a.as_chunks::<4>();
        // Estimate pressure on a shared bucket. The estimate only chooses a
        // representation. Each input contributes once in either reduction.
        let hot = groups.len() >= 2048
            && groups[..64]
                .iter()
                .filter(|v| (v[0] == v[1]) | (v[2] == v[3]))
                .count()
                >= 8;
        if hot {
            let mut blocks = vec![[0u32; 4]; nx];
            for block in groups {
                for (i, &x) in block.iter().enumerate() {
                    let bin = &mut blocks[x as usize][i];
                    *bin = bin.wrapping_add(1)
                }
            }
            for (v, block) in self.freq.iter_mut().zip(&blocks) {
                *v = block.iter().copied().fold(0u32, u32::wrapping_add);
            }
            s.split += 1;
        } else {
            for block in groups {
                for &x in block {
                    let bin = &mut self.freq[x as usize];
                    *bin = bin.wrapping_add(1)
                }
            }
        }
        for &x in tail {
            self.freq[x as usize] += 1;
        }
        s.bins += 1;
        s.reads += a.len() as u64 + if groups.len() >= 2048 { 256 } else { 0 };
    }
    fn full<M: Formula>(&self, m: &M, k: u16) -> i64 {
        let mut answer = 0i64;
        for (i, &c) in self.freq.iter().enumerate() {
            if c != 0 {
                answer += i64::from(c) * m.item(i as u16, k);
            }
        }
        answer
    }
    // Solve the unit lower triangular system. A missing proof leaves
    // frequency evaluation available even when there is no sparse mask.
    fn materialize<M: Formula>(&mut self, m: &M) -> Option<()> {
        let b = m.basis();
        let degree = b.poly.len() - 1;
        if degree == 0 {
            return None;
        }
        let mut sums = Vec::<i64>::with_capacity(b.nk);
        for k in 0..degree {
            sums.push(self.full(m, k as u16))
        }
        for k in degree..b.nk {
            let mut v = b.residual(k, &self.freq);
            for (i, &p) in b.poly.iter().enumerate().skip(1) {
                if p != 0 {
                    v -= i128::from(p) * i128::from(sums[k - i]);
                }
            }
            sums.push(i64::try_from(v).ok()?);
        }
        self.atlas = Atlas {
            sums,
            stamp: self.journal.version,
        };
        Some(())
    }
    #[inline]
    fn apply<M: Formula>(&mut self, m: &M, k: u16, index: usize, s: &mut Stats) -> Option<i64> {
        let b = m.basis();
        let law = &self.laws[index];
        let mut sum = 0i128;
        for &(t, c) in &law.terms {
            let prev = i32::from(k) + t;
            let col = self
                .columns
                .iter_mut()
                .find(|col| i32::from(col.k) == prev)?;
            let value = self.journal.repair(m, col, s)?;
            sum -= i128::from(c) * i128::from(value);
        }
        for &(t, c) in &law.rhs {
            let j = usize::try_from(i32::from(k) + t).ok()?;
            if j + 1 < b.poly.len() || j >= b.nk {
                return None;
            }
            sum += i128::from(c) * b.residual(j, &self.freq)
        }
        let den = i128::from(law.den);
        if sum % den != 0 {
            return None;
        }
        i64::try_from(sum / den).ok()
    }
    fn by_law<M: Formula>(
        &mut self,
        m: &M,
        k: u16,
        s: &mut Stats,
        note: &mut Detail,
    ) -> Option<i64> {
        let b = m.basis();
        if b.poly.len() <= 1 || self.freq.is_empty() {
            return None;
        }
        for i in 0..self.laws.len() {
            if let Some(v) = self.apply(m, k, i, s) {
                s.used += 1;
                self.laws.swap(0, i);
                note.route = "译用";
                return Some(v);
            }
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return None;
        }
        let mut offsets = [0; 16];
        let mut len = 0;
        for col in &self.columns {
            let d = i32::from(col.k) - i32::from(k);
            if d != 0 && d.unsigned_abs() <= 48 && self.journal.version - col.stamp <= LOG as u64 {
                offsets[len] = d;
                len += 1
            }
        }
        if len < 2.min(b.poly.len() - 1) {
            return None;
        }
        // A degree-d relation needs a span of at least d. A failed
        // translated support never requires a second identical elimination.
        let support = offsets[..len]
            .iter()
            .fold(1u128 << 48, |set, &d| set | (1u128 << (48 + d)));
        let span = 127 - support.leading_zeros() - support.trailing_zeros();
        if span as usize + 1 < b.poly.len() || self.failed.contains(&support) {
            return None;
        }
        s.fits += 1;
        let Some(rule) = law::invent(b.poly, b.nk, b.window, &offsets[..len]) else {
            s.refused += 1;
            if self.failed.len() == 16 {
                self.failed.remove(0);
            }
            self.failed.push(support);
            if self.last_misses > 20 {
                self.cooldown = 3
            }
            return None;
        };
        if self.laws.len() == 8 {
            self.laws.pop();
        }
        self.laws.insert(0, rule);
        let Some(value) = self.apply(m, k, 0, s) else {
            self.laws.remove(0);
            s.refused += 1;
            return None;
        };
        s.fits_ok += 1;
        s.used += 1;
        note.route = "新解";
        Some(value)
    }
    fn value<M: Formula>(
        &mut self,
        m: &M,
        k: u16,
        a: &[u16],
        s: &mut Stats,
        note: &mut Detail,
    ) -> i64 {
        let b = m.basis();
        if let Some(layout) = b.lift
            && (layout.gain == 0 || a.len() >= if b.nx < 512 { b.nx * 2 } else { b.nx / 4 })
        {
            if !self.tree.active() {
                if layout.gain == 0 {
                    self.tree.adopt(m.totals(layout, a));
                    s.reads += a.len() as u64
                } else {
                    self.count(b.nx, a, s);
                    self.tree.build(layout, &self.freq, a.len());
                    self.freq = Vec::new();
                }
                s.trees += 1;
                note.route = if layout.gain == 0 {
                    "建统计"
                } else {
                    "建索引"
                };
            } else {
                note.route = if layout.gain == 0 {
                    "用统计"
                } else {
                    "用索引"
                };
            }
            s.indexed += 1;
            return self.tree.evaluate(layout, k as usize);
        }
        if let Some(sum) = self.get(m, k, s) {
            s.hits += 1;
            note.route = "同列";
            self.last_misses = 0;
            return sum;
        }
        if let Some(v) = self.by_law(m, k, s, note) {
            self.last_misses = 0;
            self.debt = self.debt.saturating_sub(b.nx / 2);
            self.remember(k, v, b.window, s);
            return v;
        }
        self.last_misses += 1;
        if self.freq.is_empty() && a.len() >= (b.nx / 4).max(16) {
            self.count(b.nx, a, s)
        }
        let sum = if self.freq.is_empty() {
            note.route = "逐项";
            s.scans += 1;
            s.reads += a.len() as u64;
            a.iter().map(|&x| m.item(x, k)).sum()
        } else {
            let mut from_table = None;
            if let Some(&sum) = self.atlas.sums.get(k as usize) {
                let mut col = Column {
                    k,
                    sum,
                    stamp: self.atlas.stamp,
                };
                from_table = self.journal.repair(m, &mut col, s);
                if from_table.is_none() {
                    self.atlas = Atlas::default()
                }
            }
            if let Some(v) = from_table {
                s.lookups += 1;
                note.route = "查表";
                v
            } else {
                let d = b.poly.len() - 1;
                self.debt = self.debt.saturating_add(b.nx);
                let estimate = d * b.nx + b.cells.len() + b.nk * (2 + d / 4);
                if d > 0
                    && self.last_misses >= 4
                    && self.debt >= estimate
                    && self.materialize(m).is_some()
                {
                    self.debt = 0;
                    s.maps += 1;
                    note.route = "生成全表";
                    self.atlas.sums[k as usize]
                } else {
                    s.by_bins += 1;
                    note.route = "按频数";
                    self.full(m, k)
                }
            }
        };
        self.remember(k, sum, b.window, s);
        sum
    }
}
#[derive(Default)]
pub struct Detail {
    pub route: &'static str,
    pub k: u16,
}
pub struct Engine<M> {
    model: M,
    data: Vec<u16>,
    prefix: Prefix,
    envelope: Envelope,
    store: Store,
    pending: Option<(usize, u16)>,
    tries: u32,
    pub stats: Stats,
    pub last: Detail,
}
impl<M: Formula> Engine<M> {
    pub fn new(model: M, data: Vec<u16>) -> Self {
        Self {
            model,
            data,
            prefix: Prefix::default(),
            envelope: Envelope::default(),
            store: Store::default(),
            pending: None,
            tries: 0,
            stats: Stats::default(),
            last: Detail::default(),
        }
    }
    pub fn values(&self) -> &[u16] {
        &self.data
    }
    #[inline(always)]
    pub fn propose(&mut self, at: i64, val: i64, max: u16) -> Result<(), Fault> {
        let pos = usize::try_from(at)
            .ok()
            .and_then(|x| x.checked_sub(1))
            .ok_or("集合下标从 1 开始")?;
        let cell = self.data.get_mut(pos).ok_or("变更下标超出当前集合")?;
        let new = u16::try_from(val)
            .ok()
            .filter(|&v| v <= max)
            .ok_or("变更值超出集合范围")?;
        let old = *cell;
        if old != new {
            self.pending = Some((pos, old));
            *cell = new;
            self.prefix.update(pos, old, new);
            if self.envelope.len > 0 {
                self.envelope.update(old, new)
            }
            if self.store.tree.active()
                || !self.store.columns.is_empty()
                || !self.store.freq.is_empty()
            {
                if self.store.journal.version == u64::MAX {
                    self.store = Store::default()
                } else {
                    self.store.update(old, new, self.model.basis().lift)
                }
            }
        }
        Ok(())
    }
    #[inline(always)]
    pub fn finish(&mut self, ok: bool) {
        if !ok {
            if let Some((pos, old)) = self.pending {
                self.data[pos] = old
            }
            self.clear()
        }
        self.pending = None
    }
    #[inline(never)]
    fn clear(&mut self) {
        self.prefix = Prefix::default();
        self.envelope = Envelope::default();
        self.store = Store::default();
        self.tries = 0;
        self.stats.clears += 1;
        self.last = Detail {
            route: "清除",
            k: 0,
        };
    }
    #[inline(always)]
    pub fn fold(&mut self, k: u16, goal: Option<i64>) -> ResultV {
        self.last.k = k;
        if let Some(t) = goal
            && self.model.basis().cap
        {
            let cap = k.min((self.model.basis().nx - 1) as u16);
            self.last.route = "界限";
            if t <= 0 || t > i64::from(cap) * self.data.len() as i64 {
                self.stats.bounds += 1;
                return Ok(i64::from(t <= 0));
            }
            if (self
                .pending
                .is_some_and(|(p, _)| t <= i64::from(self.data[p].min(cap))))
                || self.prefix.lower(i64::from(cap), t)
            {
                self.stats.bounds += 1;
                return Ok(1);
            }
            return Ok(i64::from(self.cap_test(k, cap, t)));
        }
        // Flat, already checked access for an active exact representation.
        // A failed transaction invalidates the tree before another event.
        if self.store.tree.active()
            && let Some(layout) = self.model.basis().lift
        {
            self.last.route = if layout.gain == 0 {
                "用统计"
            } else {
                "用索引"
            };
            self.stats.indexed += 1;
            let answer = self.store.tree.evaluate(layout, k as usize);
            return Ok(goal.map_or(answer, |limit| i64::from(answer >= limit)));
        }
        // At most 128 values fit in a short, bounded reduction. A verified
        // cap plan can skip the overhead of allocating a search window.
        // Keep the sparse-only route available for measuring synthesis cost.
        if goal.is_none()
            && self.data.len() <= 128
            && self.model.basis().cap
            && self.model.basis().lift.is_some()
        {
            self.stats.scans += 1;
            self.stats.reads += self.data.len() as u64;
            self.last.route = "短扫";
            let mass = self
                .data
                .iter()
                .fold(0u32, |s, &x| s.wrapping_add(u32::from(x.min(k))));
            return Ok(i64::from(mass));
        }
        let value = self
            .store
            .value(&self.model, k, &self.data, &mut self.stats, &mut self.last);
        Ok(goal.map_or(value, |t| i64::from(value >= t)))
    }
    fn observe(&mut self, pivot: Option<u16>) {
        self.envelope.add(&self.data, pivot);
        self.stats.reads += self.data.len() as u64;
        self.stats.tangents += 1;
        self.last.route = "新切点";
    }
    #[inline(never)]
    fn cap_test(&mut self, k: u16, cap: u16, t: i64) -> bool {
        let top = i64::from(cap);
        if !self.store.tree.active() && self.store.freq.is_empty() {
            if let Some(yes) = self.envelope.prove(top, t) {
                if self.envelope.secant() {
                    self.stats.chords += 1;
                    self.last.route = "用割线";
                } else {
                    self.stats.supports += 1;
                    self.last.route = "用切线";
                }
                return yes;
            }
            let ceiling = (self.model.basis().nx - 1) as u16;
            let high = t * 2 >= top * self.data.len() as i64;
            let mut close = false;
            if high && self.data.len() >= 4096 && self.envelope.len == 0 && self.prefix.seen == 0 {
                if let Some(p) =
                    Envelope::choose(&self.data, cap, t, ceiling, &mut self.stats.reads)
                {
                    self.observe(Some(p))
                } else {
                    close = true
                }
            } else if self.envelope.len == 0 {
                if let Some(yes) =
                    self.prefix
                        .prove(&self.data, ceiling, cap, t, &mut self.stats.reads)
                {
                    self.stats.bounds += 1;
                    return yes;
                }
                if self.prefix.thin() && self.data.len() >= 4096 {
                    self.observe((self.prefix.q <= 64).then_some(1))
                }
            }
            if let Some(yes) = self.envelope.prove(top, t) {
                if self.envelope.secant() {
                    self.stats.chords += 1;
                    self.last.route = "用割线";
                }
                return yes;
            }
            self.tries = self.tries.saturating_add(1);
            if !close && self.tries < 5 && self.data.len() >= 4096 {
                if !high && self.envelope.len == 0 {
                    self.stats.reads += self.data.len() as u64;
                    self.stats.scans += 1;
                    self.last.route = "精算";
                    return Prefix::sum(&self.data, cap) >= t;
                }
                self.observe(Some(cap));
                return self.envelope.prove(top, t).expect("exact tangent");
            }
        }
        self.store
            .value(&self.model, k, &self.data, &mut self.stats, &mut self.last)
            >= t
    }
    pub fn trace(&self, seq: usize) -> String {
        if self.last.route == "清除" {
            return format!("路径 {seq} 清除");
        }
        let mut line = format!(
            "路径 {seq} {} {} {} {}",
            self.last.route,
            self.last.k,
            self.prefix.seen,
            self.store.columns.len()
        );
        if matches!(self.last.route, "新切点" | "用切线" | "用割线") {
            line.push_str(&self.envelope.detail())
        }
        if matches!(self.last.route, "新解" | "译用") {
            line.push(' ');
            line.push_str(&self.store.laws[0].encode())
        }
        line
    }
}
