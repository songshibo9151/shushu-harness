//! The output of this module is untrusted and never executable by itself.
use super::{Candidate, Problem, R, RANK, check, inference::Grid};
use std::{collections::BTreeSet, fmt::Write as _};

#[derive(Default)]
pub(super) struct Options {
    pub focus: Option<(usize, usize)>,
    pub depth: Option<usize>,
}
fn points(lo: usize, hi: usize, n: usize) -> BTreeSet<usize> {
    (0..=n).map(|j| lo + (hi - lo) * j / n).collect()
}
fn keep_minor(p: &Problem<'_>, c: &mut Candidate) {
    while !c.minor.is_empty() && !matches!(check::minor(p,&c.minor),Ok(v) if v!=0) {
        c.minor.pop();
    }
}

pub(super) fn invent(p: &Problem<'_>, opts: Options) -> R<(Candidate, String)> {
    let (lo, hi) = opts.focus.unwrap_or((0, p.nk - 1));
    if lo > hi || hi >= p.nk {
        return Err("搜索偏好区间超出参数声明范围".into());
    }
    let depth = opts.depth.unwrap_or(1);
    if !(1..=RANK).contains(&depth) {
        return Err(format!("残差特征预算为 1..{RANK}"));
    }
    let grid = Grid::build(p)?;
    let mut trace = format!(
        "{} · 从零项猜想开始 · {} 个单项值 × {} 个参数值\n",
        p.program.spec.name, p.nx, p.nk
    );
    let mut c = Candidate::zero(p.nk);
    loop {
        let Some((x, k)) = grid.mismatch(&c) else {
            super::rewrite::improve(p, &grid, &mut c, &mut trace);
            grid.fill(&mut c)?;
            keep_minor(p, &mut c);
            writeln!(
                trace,
                "第 {} 轮，找不到违反等式的格点。交给独立检验器。",
                c.terms.len() + 1
            )
            .unwrap();
            return Ok((c, trace));
        };
        writeln!(
            trace,
            "第 {} 轮 · 反例 x={x}, k={k}，原式 {}，猜想 {}/{}，修正这一行和列。",
            c.terms.len() + 1,
            grid.f(x, k),
            c.dot(x, k),
            c.scale
        )
        .unwrap();
        if c.terms.len() == RANK {
            c.minor.push((x, k));
            break;
        }
        match grid.repair(&c, (x, k)) {
            Ok(next) => c = next,
            Err(e) if p.goal.is_some() => {
                writeln!(trace, "等式分支停止，{e}").unwrap();
                break;
            }
            Err(e) => return Err(format!("{trace}{e}")),
        }
    }
    keep_minor(p, &mut c);
    if let Ok(det) = check::minor(p, &c.minor)
        && !c.minor.is_empty()
    {
        writeln!(
            trace,
            "{} 阶子式为 {det}，等式至少需 {} 个分离乘积。",
            c.minor.len(),
            c.minor.len()
        )
        .unwrap();
    }
    if p.goal.is_none() {
        return Err(format!(
            "{trace}未在 {RANK} 项预算内取得精确等式。保留原程序的逐项求和，不交付近似数值。"
        ));
    }
    // Boolean demand allows a different proof obligation. Synthesize new
    // factors with a cost model that sees only the declared domains. The focus
    // window affects the ranking, never the domains used for certification.
    writeln!(
        trace,
        "转入区间搜索 · 评分参数 {lo}..{hi} · 残差最多 {depth} 个因子"
    )
    .unwrap();
    let evidence = c.minor;
    let mut chosen = Candidate::zero(p.nk);
    let ks = points(lo, hi, 24);
    let mut pivots = points(lo, hi, 16);
    pivots.extend(points(0, p.nk - 1, 8));
    for i in 0..16 {
        if 1 << i < p.nk {
            pivots.insert(1 << i);
        }
    }
    let mut considered = 0;
    let xs = points(0, p.nx - 1, 48);
    for stage in 0..depth {
        let mut best: Option<(Candidate, usize, usize, f64)> = None;
        for &k in &pivots {
            // First largest-magnitude residual in this column. Its row and
            // column determine two *functions*, not just a scalar parameter.
            let mut high = 0;
            let mut at = 0;
            for x in 0..p.nx {
                let v = grid.difference(&chosen, x, k).abs();
                if v > high {
                    high = v;
                    at = x
                }
            }
            if high == 0 {
                continue;
            }
            let Ok(proposal) = grid.repair(&chosen, (at, k)) else {
                continue;
            };
            let Ok(score) = loss(&grid, &proposal, &ks, &xs) else {
                continue;
            };
            considered += 1;
            if best.as_ref().is_none_or(|t| score < t.3) {
                best = Some((proposal, at, k, score));
            }
        }
        let Some((next, x, k, score)) = best else {
            break;
        };
        writeln!(
            trace,
            "区间第 {} 轮 · 选取 x={x}, k={k} · 评分损失 {score:.6}",
            stage + 1
        )
        .unwrap();
        chosen = next;
    }
    if chosen.terms.is_empty() {
        return Err("无法构成可用的残差候选".into());
    }
    writeln!(
        trace,
        "共评分 {considered} 个候选。用完整定义域重新生成残差界。"
    )
    .unwrap();
    chosen.minor = evidence;
    grid.fill(&mut chosen)?;
    Ok((chosen, trace))
}

// Mean relative slack, with more weight on being able to prove sufficiency
// from an initial prefix. This is a ranking heuristic, not a correctness test.
fn loss(g: &Grid, c: &Candidate, ks: &BTreeSet<usize>, xs: &BTreeSet<usize>) -> R<f64> {
    let mut cost = 0.0;
    for &k in ks {
        let ([l, h], _) = g.extremes(c, k)?;
        let mut slack = 0i128;
        let mut norm = 0i128;
        for &x in xs {
            let e = g.difference(c, x, k);
            slack += 8 * (e - i128::from(l)) + (i128::from(h) - e);
            norm += i128::from(g.f(x, k)).abs() * i128::from(c.scale)
        }
        cost += slack as f64 / (9.0 * norm.max(i128::from(c.scale)) as f64);
    }
    Ok(cost / ks.len() as f64)
}
