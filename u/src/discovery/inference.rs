//! Infer integer functions of x and k by successive rank-one repairs.
//! R = d f - sum B_i A_i. At a counterexample (u,v), subtract
//! R(x,v) R(u,k) / R(u,v). Both the offending row and column then vanish.
//! No grammar of polynomial identities or hard-coded breakpoints is needed.
use super::{COEFF, Cache, Candidate, Factor, Problem, R};

pub(super) struct Grid {
    pub nx: usize,
    pub nk: usize,
    pub(super) values: Vec<i64>,
}
impl Grid {
    pub fn build(p: &Problem<'_>) -> R<Self> {
        let mut values = Vec::new();
        // The primitive has a cheap exact evaluator. User terms are tabulated
        // once, independent of which examples the search will request.
        if p.term.is_some() {
            let mut ctx = Cache::new(&[], &[]);
            values
                .try_reserve_exact(p.nx * p.nk)
                .map_err(|_| "逐项网格内存不足")?;
            for k in 0..p.nk {
                for x in 0..p.nx {
                    values.push(p.cell(x, k, &mut ctx)?)
                }
            }
        }
        Ok(Self {
            nx: p.nx,
            nk: p.nk,
            values,
        })
    }
    #[inline]
    pub fn f(&self, x: usize, k: usize) -> i64 {
        if self.values.is_empty() {
            x.min(k) as i64
        } else {
            self.values[k * self.nx + x]
        }
    }
    pub fn difference(&self, c: &Candidate, x: usize, k: usize) -> i128 {
        i128::from(self.f(x, k)) * i128::from(c.scale) - c.dot(x, k)
    }
    pub fn mismatch(&self, c: &Candidate) -> Option<(usize, usize)> {
        for k in 0..self.nk {
            for x in 0..self.nx {
                if self.difference(c, x, k) != 0 {
                    return Some((x, k));
                }
            }
        }
        None
    }
    pub fn extremes(&self, c: &Candidate, k: usize) -> R<([i64; 2], [i64; 2])> {
        let (mut lo, mut hi, mut small, mut large) = (i128::MAX, i128::MIN, i128::MAX, i128::MIN);
        for x in 0..self.nx {
            let target = i128::from(self.f(x, k)) * i128::from(c.scale);
            let error = target - c.dot(x, k);
            lo = lo.min(error);
            hi = hi.max(error);
            small = small.min(target);
            large = large.max(target);
        }
        let fit = |v| i64::try_from(v).map_err(|_| "残差极值超过 i64");
        Ok(([fit(lo)?, fit(hi)?], [fit(small)?, fit(large)?]))
    }
    pub fn fill(&self, c: &mut Candidate) -> R<()> {
        for k in 0..self.nk {
            (c.residual[k], c.unseen[k]) = self.extremes(c, k)?;
        }
        Ok(())
    }
    pub fn repair(&self, c: &Candidate, (u, v): (usize, usize)) -> R<Candidate> {
        let pivot = self.difference(c, u, v);
        if pivot == 0 {
            return Err("无差异的坐标不能用作反例".into());
        }
        let col: Vec<_> = (0..self.nx).map(|x| self.difference(c, x, v)).collect();
        let row: Vec<_> = (0..self.nk).map(|k| self.difference(c, u, k)).collect();
        let gc = col.iter().copied().fold(0, gcd);
        let gr = row.iter().copied().fold(0, gcd);
        // Normalize vectors before forming any products. Each gcd divides
        // |pivot|. Cancel the denominator first to keep the calculation small.
        let rest = pivot.abs() / gc;
        let common = gcd(rest, gr);
        let mult = rest / common;
        let num = pivot.signum() * (gr / common);
        let mut next = c.clone();
        next.scale = product(i128::from(c.scale), mult)?;
        for old in &mut next.terms {
            for a in &mut old.a {
                *a = product(i128::from(*a), mult)?;
            }
        }
        let b = col
            .into_iter()
            .map(|x| product(x / gc, 1))
            .collect::<R<Vec<_>>>()?;
        let a = row
            .into_iter()
            .map(|x| product(x / gr, num))
            .collect::<R<Vec<_>>>()?;
        next.terms.push(Factor { a, b });
        next.minor.push((u, v));
        Ok(next)
    }
}
fn gcd(a: i128, b: i128) -> i128 {
    let (mut a, mut b) = (a.abs(), b.abs());
    while b != 0 {
        (a, b) = (b, a % b)
    }
    a
}
fn product(a: i128, b: i128) -> R<i64> {
    a.checked_mul(b)
        .filter(|v| v.unsigned_abs() <= COEFF as u128)
        .map(|v| v as i64)
        .ok_or_else(|| "候选系数超出搜索预算，请缩小取值域或化简逐项表达式".into())
}
