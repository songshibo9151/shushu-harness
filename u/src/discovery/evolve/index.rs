// Each prefix stores two integers in one word. The proof checker verifies
// *both* width constraints at MAX_ITEMS, before any of this code is used.
#[derive(Clone, Copy, Debug)]
pub struct Layout<'a> {
    pub shift: i32,
    pub gain: i64,
    pub scale: i64,
    pub bits: u32,
    pub rank: usize,
    pub weights: &'a [u16],
    pub a: &'a [i64],
    pub b: &'a [i64],
    pub narrow: bool,
    pub uniform: bool,
    pub constant_row: bool,
}
impl Layout<'_> {
    #[inline(always)]
    pub fn weight(self, x: usize) -> u64 {
        if self.uniform {
            1
        } else {
            u64::from(self.weights[x])
        }
    }
    #[inline(always)]
    fn item(self, x: usize) -> u64 {
        self.weight(x) * (1 + ((x as u64) << self.bits))
    }
    #[inline(always)]
    pub fn residual(self, x: usize, k: usize) -> i128 {
        let h = (k as i64 - x as i64 - i64::from(self.shift)).max(0);
        i128::from(self.gain) * self.weight(x) as i128 * i128::from(h)
    }
    // Used by the generated native replay, never in the timed path.
    #[allow(dead_code)]
    pub fn matches(self, x: usize, k: usize, f: i64) -> bool {
        let row = (0..self.rank)
            .map(|j| i128::from(self.a[k * self.rank + j]) * i128::from(self.b[x * self.rank + j]))
            .sum::<i128>();
        row == (i128::from(f) - self.residual(x, k)) * i128::from(self.scale)
    }
}
#[derive(Default)]
pub(super) struct Tree {
    ready: bool,
    nodes: Vec<u64>,
    pages: Vec<u64>,
    cursor: usize,
    prior: u64,
    totals: [i64; 6],
}
impl Tree {
    #[inline(always)]
    pub fn active(&self) -> bool {
        self.ready
    }
    #[inline(always)]
    pub fn adopt(&mut self, totals: [i64; 6]) {
        self.totals = totals;
        self.ready = true
    }
    #[inline(always)]
    pub fn build(&mut self, l: Layout<'_>, freq: &[u32], n: usize) {
        let mut nodes = Vec::with_capacity(freq.len());
        self.totals = [0; 6];
        if l.constant_row {
            self.totals[0] = n as i64
        }
        for (x, &c) in freq.iter().enumerate() {
            nodes.push(u64::from(c).wrapping_mul(l.item(x)));
            if !l.constant_row {
                for j in 0..l.rank {
                    self.totals[j] =
                        self.totals[j].wrapping_add(i64::from(c).wrapping_mul(l.b[x * l.rank + j]));
                }
            }
        }
        self.pages = nodes.chunks(32).map(Self::sum).collect();
        self.nodes = nodes;
        self.ready = true;
        self.cursor = 0;
        self.prior = 0;
    }
    #[inline(always)]
    pub fn update(&mut self, l: Layout<'_>, x: usize, y: usize) {
        if l.gain != 0 {
            let a = l.item(x);
            let b = l.item(y);
            self.nodes[x] -= a;
            self.nodes[y] += b;
            self.pages[x / 32] -= a;
            self.pages[y / 32] += b;
            if x < self.cursor {
                self.prior -= a
            }
            if y < self.cursor {
                self.prior += b
            }
        }
        if !l.constant_row {
            for t in 0..l.rank {
                self.totals[t] += l.b[y * l.rank + t] - l.b[x * l.rank + t]
            }
        }
    }
    #[inline(always)]
    fn sum(slice: &[u64]) -> u64 {
        slice.iter().copied().fold(0u64, u64::wrapping_add)
    }
    #[inline(always)]
    fn prefix(&mut self, end: usize) -> u64 {
        let last = self.cursor;
        let pair = if last.abs_diff(end) <= 16 {
            if last <= end {
                self.prior + Self::sum(&self.nodes[last..end])
            } else {
                self.prior - Self::sum(&self.nodes[end..last])
            }
        } else {
            Self::sum(&self.pages[..end / 32]) + Self::sum(&self.nodes[end / 32 * 32..end])
        };
        self.prior = pair;
        self.cursor = end;
        pair
    }
    #[inline(always)]
    pub fn evaluate(&mut self, l: Layout<'_>, k: usize) -> i64 {
        let q = k as i64 - i64::from(l.shift);
        let end = (q.max(0) as usize).min(self.nodes.len());
        let pair = if l.gain == 0 { 0 } else { self.prefix(end) };
        let count = (pair & ((1 << l.bits) - 1)) as i64;
        let moment = (pair >> l.bits) as i64;
        if l.narrow {
            let mut sum = 0i64;
            for j in 0..l.rank {
                sum = sum.wrapping_add(self.totals[j].wrapping_mul(l.a[k * l.rank + j]))
            }
            assert_eq!(sum % l.scale, 0, "unproved division");
            return sum / l.scale + l.gain * (q * count - moment);
        }
        let hinge = i128::from(l.gain) * i128::from(q * count - moment);
        let mut sum = 0i128;
        for j in 0..l.rank {
            sum += i128::from(self.totals[j]) * i128::from(l.a[k * l.rank + j])
        }
        let den = i128::from(l.scale);
        assert_eq!(sum % den, 0, "unproved division");
        i64::try_from(sum / den + hinge).expect("verified aggregate")
    }
}
