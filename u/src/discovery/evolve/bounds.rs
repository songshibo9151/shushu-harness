// A prefix at a single cap supplies two reusable inequalities. Reaching
// neither bound only schedules more work. It is never a Boolean guess.
#[derive(Default)]
pub(super) struct Prefix {
    pub seen: usize,
    pub q: u16,
    pub mass: i64,
}
impl Prefix {
    #[inline]
    pub fn update(&mut self, i: usize, old: u16, next: u16) {
        if i < self.seen {
            self.mass += i64::from(next.min(self.q)) - i64::from(old.min(self.q))
        }
    }
    #[inline]
    pub fn lower(&self, k: i64, t: i64) -> bool {
        let q = i64::from(self.q);
        q > 0 && self.mass * k.min(q) >= t * q
    }
    #[inline]
    fn conclusion(&self, n: usize, k: i64, t: i64) -> Option<bool> {
        let q = i64::from(self.q);
        if self.mass * k.min(q) >= t * q {
            Some(true)
        } else if self.mass * k.max(q) + (n - self.seen) as i64 * k * q < t * q {
            Some(false)
        } else {
            None
        }
    }
    pub fn thin(&self) -> bool {
        self.seen >= 128 && self.mass * 16 < i64::from(self.q) * self.seen as i64
    }
    pub fn prove(
        &mut self,
        values: &[u16],
        ceiling: u16,
        cap: u16,
        t: i64,
        reads: &mut u64,
    ) -> Option<bool> {
        let k = i64::from(cap);
        let n = values.len();
        // Caller discharged t<=0 and t>n*k, so products are < 2^57.
        if self.q != 0 {
            if let Some(v) = self.conclusion(n, k, t) {
                return Some(v);
            }
            if k > i64::from(self.q) * 12 && self.seen < n / 2 {
                *self = Self::default()
            }
        }
        if self.q == 0 {
            self.q = if cap <= 64 {
                64.min(ceiling)
            } else {
                ((u32::from(ceiling) + 1) * 5 / 8).max(1) as u16
            };
            if t * 5 >= k * 4 * n as i64 {
                self.q = cap
            }
        }
        let q = i64::from(self.q);
        let need = (t * q + k.min(q) - 1) / k.min(q);
        while self.seen < n {
            let aim = if self.seen == 0 {
                let guess = (need / q) as usize;
                if q <= 64 {
                    guess + guess / 16
                } else {
                    guess + guess / 2
                }
            } else if self.mass == 0 {
                n
            } else {
                let pred =
                    (need as i128 * self.seen as i128 / self.mass as i128).min(n as i128) as usize;
                pred + pred / 24
            };
            let end = aim.min(n).max(self.seen + 1).next_multiple_of(128).min(n);
            self.mass += Self::sum(&values[self.seen..end], self.q);
            *reads += (end - self.seen) as u64;
            self.seen = end;
            if let Some(v) = self.conclusion(n, k, t) {
                return Some(v);
            }
            if self.thin() {
                return None;
            }
        }
        None
    }
    #[inline]
    pub fn sum(a: &[u16], q: u16) -> i64 {
        // 1023*64 < 2^16, 65536*65535 < 2^32.
        let mut sum = 0;
        if q == 1 {
            for b in a.chunks(32768) {
                sum += i64::from(
                    b.iter()
                        .fold(0u16, |s, &v| s.wrapping_add(u16::from(v != 0))),
                )
            }
        } else if q <= 64 {
            let (chunks, tail) = a.as_chunks::<1023>();
            for b in chunks {
                let part = b.iter().fold(0u16, |s, &v| s.wrapping_add(v.min(q)));
                sum += i64::from(part)
            }
            sum += i64::from(tail.iter().fold(0u16, |s, &v| s.wrapping_add(v.min(q))))
        } else {
            for b in a.chunks(65536) {
                sum += i64::from(
                    b.iter()
                        .fold(0u32, |s, &v| s.wrapping_add(u32::from(v.min(q)))),
                )
            }
        }
        sum
    }
}

// A supporting line is inferred from a measured value and an observed
// count, not a distribution assumption. The predicted crossing is only used
// to choose a measurement. Each answer still needs a one-sided proof.
#[derive(Default, Clone, Copy, Debug)]
struct Point {
    p: i64,
    mass: i64,
    count: i64,
}
impl Point {
    fn new(data: &[u16], p: u16) -> Self {
        if p == 1 {
            let mass = Prefix::sum(data, 1);
            return Self {
                p: 1,
                mass,
                count: mass,
            };
        }
        let (mut mass, mut count) = (0i64, 0i64);
        // Up to 32768 indicator contributions fit in u16. The clipped
        // integral can require 31 bits over that very same reduction.
        for group in data.chunks(32768) {
            let (mut a, mut b) = (0u32, 0u16);
            for &v in group {
                a = a.wrapping_add(u32::from(v.min(p)));
                b = b.wrapping_add(u16::from(v >= p));
            }
            mass += i64::from(a);
            count += i64::from(b);
        }
        Self {
            p: i64::from(p),
            mass,
            count,
        }
    }
    fn top(data: &[u16]) -> Self {
        let mut mass = 0;
        let mut high = 0;
        for group in data.chunks(65536) {
            let mut total = 0u32;
            for &v in group {
                total = total.wrapping_add(u32::from(v));
                high = high.max(v);
            }
            mass += i64::from(total);
        }
        Self {
            p: i64::from(high) + 1,
            mass,
            count: 0,
        }
    }
    #[inline]
    fn update(&mut self, old: u16, new: u16) {
        let (x, y) = (i64::from(old), i64::from(new));
        self.mass += y.min(self.p) - x.min(self.p);
        self.count += i64::from(y >= self.p) - i64::from(x >= self.p)
    }
    #[inline]
    fn prove(&self, k: i64, t: i64) -> Option<bool> {
        if self.mass + (k - self.p) * self.count < t {
            Some(false)
        } else if self.mass * k.min(self.p) >= t * self.p {
            Some(true)
        } else {
            None
        }
    }
}
#[derive(Default)]
pub(super) struct Envelope {
    points: [Point; 2],
    pub len: usize,
    last: usize,
}
impl Envelope {
    #[inline]
    pub fn update(&mut self, old: u16, new: u16) {
        for point in &mut self.points[..self.len] {
            point.update(old, new)
        }
    }
    #[inline]
    pub fn prove(&mut self, k: i64, t: i64) -> Option<bool> {
        for i in 0..self.len {
            if let Some(v) = self.points[i].prove(k, t) {
                self.last = i;
                return Some(v);
            }
        }
        // The secant of two exact observations is a lower bound. This
        // only supplies a true result, and each endpoint tracks every edit.
        if self.len == 2 {
            let [a, b] = self.points;
            let (l, r) = if a.p <= b.p { (a, b) } else { (b, a) };
            if l.p < k && k < r.p && (r.p - k) * l.mass + (k - l.p) * r.mass >= (r.p - l.p) * t {
                self.last = 2;
                return Some(true);
            }
        }
        None
    }
    pub fn add(&mut self, data: &[u16], pivot: Option<u16>) {
        let p = pivot.map_or_else(|| Point::top(data), |q| Point::new(data, q));
        self.last = 0;
        self.points[1] = self.points[0];
        self.points[0] = p;
        self.len = (self.len + 1).min(2)
    }
    pub fn secant(&self) -> bool {
        self.last == 2
    }
    pub fn detail(&self) -> String {
        if self.secant() {
            format!(" q={},{}", self.points[0].p, self.points[1].p)
        } else {
            format!(" q={}", self.points[self.last].p)
        }
    }
    // Fit n*k - S(k) ≈ a*k² from a short prefix. No response is
    // ever taken from this model. Near a crossing, use exact indexing.
    pub fn choose(data: &[u16], cap: u16, t: i64, ceiling: u16, reads: &mut u64) -> Option<u16> {
        let k = i64::from(cap);
        let n = data.len() as i64;
        let sample = &data[..4096.min(data.len())];
        *reads += sample.len() as u64;
        let m = sample.len() as i64;
        let probe = (ceiling / 2).max(1);
        let x = i64::from(probe);
        let gap = m * x - Prefix::sum(sample, probe);
        if gap == 0 {
            return Some(ceiling);
        }
        let root = i128::from(n * k - t) * i128::from(m) * i128::from(x) * i128::from(x)
            / (i128::from(gap) * i128::from(k) * i128::from(n));
        if (root - i128::from(k)).abs() <= i128::from(ceiling / 32 + 1) {
            return None;
        }
        let q = root * 7 / 8;
        Some(q.clamp(1, i128::from(ceiling)) as u16)
    }
}
