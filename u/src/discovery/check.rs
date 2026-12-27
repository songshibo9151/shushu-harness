//! Trusted core for the mathematical rewrite. It never calls the synthesizer,
//! its sampling code, its cost model, or its intermediate grid.
use super::{COEFF, Cache, Candidate, MAX_ITEMS, Problem, R, RANK};

pub(super) struct Checked<'a> {
    pub data: Candidate,
    pub problem: &'a Problem<'a>,
    pub peak: i128,
    pub determinant: Option<i128>,
    pub dual: Option<Vec<i64>>,
    pub ceiling: Option<Vec<i64>>,
    pub support: bool,
    pub curve: bool,
    pub nonnegative_tail: bool,
    _seal: (),
}
fn maxabs(v: &[i64]) -> i128 {
    v.iter().map(|&n| i128::from(n).abs()).max().unwrap_or(0)
}

// A nonzero r x r minor is an independent lower bound on the number of
// separable products required. No minimality claim for more general programs.
pub(super) fn minor(p: &Problem<'_>, pairs: &[(usize, usize)]) -> R<i128> {
    if pairs.len() > RANK + 1 || pairs.iter().any(|&(x, k)| x >= p.nx || k >= p.nk) {
        return Err("子式坐标不属于定义域".into());
    }
    let mut ctx = Cache::new(&[], &[]);
    let n = pairs.len();
    let mut m = [[0i128; RANK + 1]; RANK + 1];
    for (i, &(x, _)) in pairs.iter().enumerate() {
        for (j, &(_, k)) in pairs.iter().enumerate() {
            m[i][j] = i128::from(p.cell(x, k, &mut ctx)?);
        }
    }
    fn det(m: &[[i128; RANK + 1]; RANK + 1], i: usize, cols: usize) -> Option<i128> {
        if cols == 0 {
            return Some(1);
        }
        let mut remaining = cols;
        let mut a = 0i128;
        let mut sign = 1i128;
        while remaining != 0 {
            let j = remaining.trailing_zeros() as usize;
            remaining &= remaining - 1;
            if m[i][j] != 0 {
                let co = det(m, i + 1, cols ^ (1 << j))?;
                a = a.checked_add(sign.checked_mul(m[i][j])?.checked_mul(co)?)?;
            }
            sign = -sign
        }
        Some(a)
    }
    det(&m, 0, (1 << n) - 1).ok_or_else(|| "子式超出 i128，不能证明该秩下界".into())
}

pub(super) fn verify<'a>(p: &'a Problem<'a>, c: Candidate) -> R<Checked<'a>> {
    if !(1..=COEFF).contains(&c.scale)
        || c.terms.len() > RANK
        || c.residual.len() != p.nk
        || c.unseen.len() != p.nk
    {
        return Err("证书的维数或正分母不符合约定".into());
    }
    let exact = c.exact();
    if !exact && p.goal.is_none() {
        return Err("数值输出必须是恒等式，不能用区间替代".into());
    }
    let n = MAX_ITEMS as i128;
    let d = i128::from(c.scale);
    let mut peak = d * p.threshold_abs();
    let mut features = vec![];
    for t in &c.terms {
        let b = maxabs(&t.b);
        if t.a.len() != p.nk || t.b.len() != p.nx || b > COEFF.into() || maxabs(&t.a) > COEFF.into()
        {
            return Err("证书的因子越界或长度错误".into());
        }
        // Every cumulative feature is a sum over an actual sub-multiset.
        // Editing subtracts the old contribution BEFORE adding the new one.
        peak = peak.max(n * b);
        features.push(b);
    }
    for k in 0..p.nk {
        let dot: i128 = c
            .terms
            .iter()
            .zip(&features)
            .map(|(t, b)| i128::from(t.a[k]).abs() * b)
            .sum();
        let [l, h] = c.residual[k];
        let [a, b] = c.unseen[k];
        if l > h || a > b {
            return Err(format!("反例 k={k}，上下界倒置"));
        }
        // For p seen items: p*(dot+|residual|) + (n-p)*|unseen|.
        peak = peak
            .max(n * (dot + maxabs(&[l, h])))
            .max(n * maxabs(&[a, b]));
    }
    if peak > i128::from(i64::MAX) {
        return Err(format!("无法证明中间量不溢出 i64，保守界 {peak}"));
    }

    // Independently interpret the ORIGINAL term, including lazy branches and
    // checked arithmetic. Check every cell, not just the counterexamples.
    let mut ctx = Cache::new(&[], &[]);
    // Derive a second majorant from the complete graph, independently of
    // the selected factorization. The least nonnegative integer slope beta
    // satisfies d*f(x,k) <= beta(k)*B0(x). Zero B needs a separate check.
    let mut slope = vec![0i64; p.nk];
    let mut ceiling = vec![i64::MIN; p.nx];
    let mut dual_ok = !exact && c.terms.len() == 1 && c.terms[0].b.iter().all(|&b| b >= 0);
    let mut support = !exact;
    let mut curve = !exact && p.nk > 1;
    let mut last = vec![0i64; p.nx];
    let mut slope_prev = vec![i64::MAX; p.nx];
    for (k, beta) in slope.iter_mut().enumerate() {
        let mut prev = 0i128;
        let [l, h] = c.residual[k].map(i128::from);
        let [a, b] = c.unseen[k].map(i128::from);
        let mut tight = [i128::MAX, i128::MIN, i128::MAX, i128::MIN];
        for (x, limit) in ceiling.iter_mut().enumerate() {
            let f = p.cell(x, k, &mut ctx)?;
            if curve {
                if k == 0 {
                    curve &= f == 0;
                } else {
                    let slope = f - last[x];
                    curve &= slope >= 0 && slope <= slope_prev[x];
                    slope_prev[x] = slope;
                }
                last[x] = f;
            }
            let target = d * i128::from(f);
            // Discover whether the observed maximum (rather than the type
            // maximum) can be used. f is increasing, f/x is decreasing.
            let cur = i128::from(f);
            support &= if x == 0 {
                f == 0
            } else {
                prev <= cur && prev * x as i128 >= cur * (x as i128 - 1)
            };
            prev = cur;
            *limit = (*limit).max(f);
            if dual_ok && target > 0 {
                let z = i128::from(c.terms[0].b[x]);
                if z == 0 {
                    dual_ok = false
                } else if target > i128::from(*beta) * z {
                    *beta = ((target + z - 1) / z) as i64;
                }
            }
            let guess = c.dot(x, k);
            let r = target - guess;
            if !(l..=h).contains(&r) || !(a..=b).contains(&target) {
                return Err(format!(
                    "反例 x={x}, k={k}，原式 {f}，放大后 {target}，候选 {guess}，残差 {r} 不满足 [{l},{h}] 或原值不在 [{a},{b}]"
                ));
            }
            tight[0] = tight[0].min(r);
            tight[1] = tight[1].max(r);
            tight[2] = tight[2].min(target);
            tight[3] = tight[3].max(target);
        }
        if tight != [l, h, a, b] {
            return Err(format!("k={k} 的证书不是可复现的紧界，实际 {tight:?}"));
        }
    }
    let dual = if dual_ok {
        let bound = n * features[0] * maxabs(&slope);
        if bound <= i128::from(i64::MAX) {
            peak = peak.max(bound);
            Some(slope)
        } else {
            None
        }
    } else {
        None
    };
    support &= ceiling.iter().enumerate().all(|(x, &v)| x as i64 == v);
    curve &= support;
    let nonnegative_tail = c.residual.iter().chain(&c.unseen).all(|pair| pair[0] >= 0);
    let ceiling = (!exact).then_some(ceiling);
    let determinant = if c.minor.is_empty() {
        None
    } else {
        let det = minor(p, &c.minor)?;
        if det == 0 || (exact && c.minor.len() > c.terms.len()) {
            return Err("秩下界证据无效".into());
        }
        Some(det)
    };
    Ok(Checked {
        data: c,
        problem: p,
        peak,
        determinant,
        dual,
        ceiling,
        support,
        curve,
        nonnegative_tail,
        _seal: (),
    })
}

impl Checked<'_> {
    pub fn conclusion(&self) -> String {
        let p = self.problem;
        let c = &self.data;
        let kind = if c.exact() {
            "恒等式"
        } else {
            "残差区间"
        };
        let mut s = format!(
            "{} · {kind}成立 · {} × {} = {} 格全部通过\n{} 项因子 · 分母 {} · 集合长度 1..{MAX_ITEMS} · i64 归约中间量绝对值上界 {}\n",
            p.program.spec.name,
            p.nx,
            p.nk,
            p.nx * p.nk,
            c.terms.len(),
            c.scale,
            self.peak
        );
        if let Some(det) = self.determinant {
            let r = c.minor.len();
            s.push_str(&format!(
                "非零 {r} 阶子式 = {det}，精确分离表示至少需要 {r} 项"
            ));
            if c.exact() && r == c.terms.len() {
                s.push_str("，已达此下界")
            }
            s.push('\n')
        }
        if c.exact() {
            s.push_str(
                "逐项相等可相加。修改已读元素时先减旧项、再加新项，故任意次合法更新保持等式。\n",
            )
        } else {
            s.push_str("已读部分累加残差界，未读部分累加原值界。下界达标可答真，上界严格不足可答假，否则精确计算。\n")
        }
        s
    }
}
