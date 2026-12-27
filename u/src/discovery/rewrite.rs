//! Alternative bases for an exact decomposition. The objective first rules
//! out unsafe intermediates, then favors low rank and cheap per-item code.
//! No transformation is trusted until the independent checker has replayed it.
use super::{COEFF, Candidate, Factor, Grid, MAX_ITEMS, Problem, RANK, shape::Shape};
use std::fmt::Write as _;

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b)
    }
    a.abs()
}
fn reduce(c: &mut Candidate) {
    for t in &mut c.terms {
        let g = t.b.iter().copied().fold(0, gcd);
        if g > 1
            && t.a.iter().all(|a| {
                a.checked_mul(g)
                    .is_some_and(|v| v.unsigned_abs() <= COEFF as u64)
            })
        {
            for b in &mut t.b {
                *b /= g
            }
            for a in &mut t.a {
                *a *= g
            }
        }
        if t.b.iter().all(|&x| x <= 0) {
            for v in t.a.iter_mut().chain(&mut t.b) {
                *v = -*v
            }
        }
    }
    let g = c
        .terms
        .iter()
        .flat_map(|t| &t.a)
        .copied()
        .fold(c.scale, gcd);
    if g > 1 {
        for a in c.terms.iter_mut().flat_map(|t| &mut t.a) {
            *a /= g
        }
        c.scale /= g
    }
}
fn size(v: &[i64]) -> i128 {
    v.iter()
        .map(|&a| i128::from(a).abs())
        .max()
        .unwrap_or_default()
}
fn weight(v: &[i64]) -> usize {
    match Shape::infer(v) {
        Shape::Constant(_) => 0,
        Shape::Clip(_) | Shape::Poly(0, 1, 0) | Shape::Window(..) => 1,
        Shape::Poly(0, 1, 2) => 2,
        Shape::Poly(..) => 4,
        Shape::Hinge(..) | Shape::Clamp(..) => 5,
        Shape::Table(t) => 7 + t.len().min(64),
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Cost {
    unsafe_path: bool,
    rank: usize,
    weight: usize,
    peak: i128,
    denominator: i64,
}
fn cost(p: &Problem<'_>, c: &Candidate) -> Cost {
    let mut weight_sum = 0;
    let mut bound = 0;
    let mut illegal = false;
    for t in &c.terms {
        let x = size(&t.b);
        let y = size(&t.a);
        illegal |= x.max(y) > i128::from(COEFF);
        bound += x * y.max(1);
        weight_sum += weight(&t.b) * 4 + weight(&t.a);
    }
    let peak = (bound * MAX_ITEMS as i128).max(i128::from(c.scale) * p.threshold_abs());
    Cost {
        unsafe_path: illegal || peak > i128::from(i64::MAX),
        rank: c.terms.len(),
        weight: weight_sum,
        peak,
        denominator: c.scale,
    }
}

// f(x,0) + f(0,k) - f(0,0) is one possible initial approximation.
// Residual repair will learn any remaining mixed dependence.
fn centered(grid: &Grid) -> Option<Candidate> {
    let mut alt = Candidate::zero(grid.nk);
    let col: Vec<_> = (0..grid.nx).map(|x| grid.f(x, 0)).collect();
    let row: Vec<_> = (0..grid.nk).map(|k| grid.f(0, k) - grid.f(0, 0)).collect();
    if size(&col).max(size(&row)) > i128::from(COEFF) {
        return None;
    }
    if size(&col) > 0 {
        alt.terms.push(Factor {
            a: vec![1; grid.nk],
            b: col,
        })
    }
    if size(&row) > 0 {
        alt.terms.push(Factor {
            a: row,
            b: vec![1; grid.nx],
        })
    }
    while let Some(pivot) = grid.mismatch(&alt) {
        if alt.terms.len() >= RANK {
            return None;
        }
        alt = grid.repair(&alt, pivot).ok()?;
    }
    // A minor inferred after centering is not a minor of the original grid.
    alt.minor.clear();
    Some(alt)
}

pub fn improve(p: &Problem<'_>, g: &Grid, c: &mut Candidate, trace: &mut String) {
    let evidence = c.minor.clone();
    reduce(c);
    let mut best = cost(p, c);
    let initial = best;
    let mut count = 1usize;
    if c.terms.len() >= 2
        && let Some(mut t) = centered(g)
    {
        count += 1;
        reduce(&mut t);
        let score = cost(p, &t);
        if score < best {
            best = score;
            *c = t
        }
    }
    // Search elementary changes of basis. B_i += z B_j and A_j -= z A_i
    // cancel exactly, even with negative entries. Search can stop at any time.
    for _ in 0..5 {
        let base = c.clone();
        let before = best;
        for i in 0..base.terms.len() {
            for j in 0..base.terms.len() {
                if i == j {
                    continue;
                }
                for z in [-4, -3, -2, -1, 1, 2, 3, 4] {
                    let mut t = base.clone();
                    for (b, &v) in t.terms[i].b.iter_mut().zip(&base.terms[j].b) {
                        *b += z * v
                    }
                    for (a, &v) in t.terms[j].a.iter_mut().zip(&base.terms[i].a) {
                        *a -= z * v
                    }
                    if size(&t.terms[i].b).max(size(&t.terms[j].a)) > i128::from(COEFF) {
                        continue;
                    }
                    reduce(&mut t);
                    count += 1;
                    let score = cost(p, &t);
                    if score < best {
                        best = score;
                        *c = t
                    }
                }
            }
        }
        if before == best {
            break;
        }
    }
    c.minor = evidence;
    if initial.unsafe_path {
        writeln!(
            trace,
            "初始拆分的中间量保守界 {}，拒绝直接采用。",
            initial.peak
        )
        .unwrap();
    }
    writeln!(
        trace,
        "检查 {count} 种表示，选中 {} 项，估计中间量上界 {}。",
        best.rank, best.peak
    )
    .unwrap();
}
