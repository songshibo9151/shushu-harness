//! Look for a translated shape in the *observed residual columns*.
//! The impulse of (1-L)^2 on max(k-u,0) sits at u+1. If P contains
//! those two factors, the quotient predicts that impulse's whole footprint.
//! A low-rank repair learns the remaining function, including edge effects.
use super::super::{COEFF, Candidate, RANK};
use super::{Grid, Proof, index_proof::Lift};
use std::collections::BTreeMap;

fn integrate(p: &[i64]) -> Option<Vec<i64>> {
    let mut v = p.to_owned();
    for _ in 0..2 {
        for j in 1..v.len() {
            v[j] += v[j - 1]
        }
        if v.pop() != Some(0) {
            return None;
        }
    }
    Some(v)
}
fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b)
    }
    a.abs()
}
fn fit(grid: &Grid, doc: &Proof, s: &[i64], shift: i32) -> Option<Lift> {
    if shift.unsigned_abs() > 65535 {
        return None;
    }
    let mut values = vec![None; grid.nx];
    let mut common = 0;
    for k in doc.poly.len() - 1..grid.nk {
        for &(x, v) in &doc.cells[doc.offsets[k] as usize..doc.offsets[k + 1] as usize] {
            let j = usize::try_from(k as i32 - i32::from(x) - shift - 1).ok()?;
            let d = *s.get(j)?;
            if d == 0 || v % d != 0 {
                return None;
            }
            let y = v / d;
            if y.unsigned_abs() > COEFF as u64
                || values[x as usize].replace(y).is_some_and(|w| w != y)
            {
                return None;
            }
            common = gcd(common, y);
        }
    }
    if common == 0 {
        return None;
    }
    let sign = values.iter().flatten().next()?.signum();
    let gain = common * sign;
    // A truncated footprint can leave a few weights undetermined.
    // A short observed period is only a proposal. The full identity, not
    // extrapolation, decides whether we may accept the completed vector.
    for (x, v) in values.iter_mut().enumerate() {
        if v.is_none()
            && s.iter().enumerate().any(|(i, &c)| {
                let k = x as i32 + shift + 1 + i as i32;
                c != 0 && (doc.poly.len() as i32 - 1..grid.nk as i32).contains(&k)
            })
        {
            *v = Some(0)
        }
    }
    if values.contains(&None) {
        for p in 1..=32.min(grid.nx / 2) {
            let mut period = vec![None; p];
            if values
                .iter()
                .enumerate()
                .all(|(j, &v)| v.is_none_or(|w| period[j % p].replace(w).is_none_or(|t| t == w)))
                && period.iter().all(Option::is_some)
            {
                for (j, t) in values.iter_mut().enumerate() {
                    *t = period[j % p]
                }
                break;
            }
        }
    }
    let weights = values
        .iter()
        .map(|v| u16::try_from(v.unwrap_or(0) / gain).ok())
        .collect::<Option<Vec<_>>>()?;
    let mut filtered = Grid {
        nx: grid.nx,
        nk: grid.nk,
        values: Vec::new(),
    };
    filtered.values.try_reserve_exact(grid.nk * grid.nx).ok()?;
    for k in 0..grid.nk {
        for (x, &w) in weights.iter().enumerate() {
            let hinge = (k as i64 - x as i64 - i64::from(shift)).max(0);
            let remaining = grid.f(x, k) - hinge * gain * i64::from(w);
            filtered.values.push(remaining);
        }
    }
    factor(&filtered, weights, gain, shift, None)
}
fn factor(
    grid: &Grid,
    weights: Vec<u16>,
    gain: i64,
    shift: i32,
    p: Option<&super::Problem<'_>>,
) -> Option<Lift> {
    let mut factors = Candidate::zero(grid.nk);
    while let Some(pos) = grid.mismatch(&factors) {
        if factors.terms.len() >= RANK {
            return None;
        }
        factors = grid.repair(&factors, pos).ok()?;
    }
    if let Some(p) = p {
        super::super::rewrite::improve(p, grid, &mut factors, &mut String::new());
    }
    let rank = factors.terms.len();
    let mut a = Vec::with_capacity(grid.nk * rank);
    let mut b = Vec::with_capacity(grid.nx * rank);
    for k in 0..grid.nk {
        a.extend(factors.terms.iter().map(|f| f.a[k]))
    }
    for x in 0..grid.nx {
        b.extend(factors.terms.iter().map(|f| f.b[x]))
    }
    let mut result = Lift {
        shift,
        gain,
        scale: factors.scale,
        rank,
        weights,
        a,
        b,
        bits: 0,
        narrow: false,
        uniform: false,
        constant_row: false,
    };
    result.prepare(grid.nx, grid.nk).ok()?;
    Some(result)
}
pub(super) fn infer(p: &super::Problem<'_>, grid: &Grid, doc: &Proof) -> Option<Lift> {
    translated(grid, doc).or_else(|| factor(grid, vec![0; grid.nx], 0, 0, Some(p)))
}
fn translated(grid: &Grid, doc: &Proof) -> Option<Lift> {
    if grid.nx < 128 || grid.nk < 128 || doc.cells.len() < 8 {
        return None;
    }
    let s = integrate(&doc.poly)?;
    let mut votes = BTreeMap::<i32, usize>::new();
    for k in doc.poly.len() - 1..grid.nk {
        for &(x, v) in &doc.cells[doc.offsets[k] as usize..doc.offsets[k + 1] as usize] {
            for (j, &c) in s.iter().enumerate() {
                if c != 0 && v % c == 0 {
                    *votes
                        .entry(k as i32 - i32::from(x) - 1 - j as i32)
                        .or_default() += 1;
                }
            }
        }
    }
    let mut shifts = votes.into_iter().collect::<Vec<_>>();
    shifts.sort_unstable_by_key(|&(x, n)| (std::cmp::Reverse(n), x.unsigned_abs(), x));
    shifts
        .iter()
        .take(3)
        .find_map(|&(x, _)| fit(grid, doc, &s, x))
}
