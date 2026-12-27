//! Only source, a bounded polynomial and its exact sparse residuals cross
//! this boundary. The consumer does not depend on the grammar or any trace.
use super::{Problem, R, index_proof::Lift};
use crate::runtime::Cache;
use std::fmt::Write;

pub(super) const CELLS: usize = 262_144;
pub(super) const MAX_WIDTH: usize = 32;
#[derive(Clone, Debug)]
pub(super) struct Proof {
    pub cap: bool,
    pub lift: Option<Lift>,
    pub poly: Vec<i64>,
    pub offsets: Vec<u32>,
    pub cells: Vec<(u16, i64)>,
}
pub(super) fn window(p: &Problem<'_>) -> usize {
    p.program.window.unwrap_or(12)
}
impl Proof {
    pub fn encode(&self, p: &Problem<'_>) -> String {
        let mut s = format!(
            "U5-PROOF-1 {}\n{}\nsize {} {} {} {}\nmask",
            p.source.len(),
            p.source,
            p.nx,
            p.nk,
            window(p),
            u8::from(self.cap)
        );
        for c in &self.poly {
            write!(s, " {c}").unwrap()
        }
        s.push('\n');
        if let Some(l) = &self.lift {
            l.write(&mut s)
        }
        for k in 0..p.nk {
            let start = self.offsets[k] as usize;
            let end = self.offsets[k + 1] as usize;
            if start == end {
                continue;
            }
            write!(s, "at {k}").unwrap();
            for (x, v) in &self.cells[start..end] {
                write!(s, " {x} {v}").unwrap()
            }
            s.push('\n');
        }
        writeln!(s, "end {}", self.cells.len()).unwrap();
        s
    }
    pub fn decode(p: &Problem<'_>, s: &str) -> R<Self> {
        let s0 = s
            .strip_prefix(&format!("U5-PROOF-1 {}\n", p.source.len()))
            .and_then(|rest| rest.strip_prefix(p.source))
            .and_then(|v| v.strip_prefix('\n'))
            .ok_or("第五版证书与源程序不一致，须重新推导")?;
        let mut rows = s0.lines().peekable();
        let cap = rows
            .next()
            .and_then(|s| s.split_ascii_whitespace().last())
            .ok_or("缺少模式")?
            == "1";
        let mut poly = vec![];
        for c in rows
            .next()
            .and_then(|r| r.strip_prefix("mask "))
            .ok_or("缺少算子")?
            .split_ascii_whitespace()
        {
            if poly.len() > MAX_WIDTH {
                return Err("算子超过 32 阶".into());
            }
            poly.push(c.parse::<i64>().map_err(|_| "算子不是整数")?)
        }
        if poly.first() != Some(&1)
            || poly.last().unwrap().unsigned_abs() != 1
            || poly.len() > p.nk
            || poly.iter().map(|v| i128::from(*v).abs()).sum::<i128>() > 64
        {
            return Err("算子须以 1 开头、±1 结尾，绝对值之和至多 64，阶数应小于参数宽度".into());
        }
        let lift = Lift::parse(&mut rows, p.nx, p.nk)?;
        let mut cells = vec![];
        let mut offsets = vec![0u32];
        for row in rows {
            if row.starts_with("end ") {
                break;
            }
            let mut col = row
                .strip_prefix("at ")
                .ok_or("证书出现未知指令")?
                .split_ascii_whitespace();
            let k = col
                .next()
                .and_then(|n| n.parse::<usize>().ok())
                .ok_or("缺少参数位置")?;
            if k >= p.nk || k + 1 < offsets.len() || k + 1 < poly.len() || poly.len() == 1 {
                return Err("校正列越界、重复或落在起始列".into());
            }
            offsets.resize(k + 1, cells.len() as u32);
            let mut prev = None;
            while let Some(v) = col.next() {
                let x = v.parse::<u16>().map_err(|_| "校正下标无效")?;
                let y = col
                    .next()
                    .and_then(|s| s.parse::<i64>().ok())
                    .ok_or("校正量无效")?;
                if x as usize >= p.nx
                    || prev.is_some_and(|w| x <= w)
                    || y == 0
                    || cells.len() >= CELLS
                    || cells.len() - offsets[k] as usize >= 64
                {
                    return Err("校正必须稀疏、非零、按序且位于值域内".into());
                }
                cells.push((x, y));
                prev = Some(x);
            }
            offsets.push(cells.len() as u32);
        }
        offsets.resize(p.nk + 1, cells.len() as u32);
        let result = Self {
            cap,
            poly,
            lift,
            offsets,
            cells,
        };
        if result.encode(p) != s {
            return Err("证书长度、格式、配置或结尾不符".into());
        }
        Ok(result)
    }
}
pub(super) struct Checked {
    pub proof: Proof,
    pub peak: i64,
    _seal: (),
}
impl Checked {
    pub fn describe(&self, p: &Problem<'_>) -> String {
        let q = &self.proof;
        let formula = if q.poly.len() > 1 {
            format!(
                "P(L) = {:?} · L 将参数退一格 · {} 个非零校正\n每个参数列 k ≥ {}，P(L) 作用于总数恰等于各项校正乘当前频数之和。",
                q.poly,
                q.cells.len(),
                q.poly.len() - 1
            )
        } else {
            "未采用稀疏递推。可使用原式、同列修正和精确频数。".to_owned()
        };
        let extra = q.lift.as_ref().map_or_else(String::new, |v| {
            if v.gain == 0 {
                return format!(
                    "可复用统计量 {} 个 · 分母 {} · 全域等式已验\n",
                    v.rank, v.scale
                );
            }
            format!(
                "索引等式已验 · 位移 {} · 权重因子 {} · 秩 {} · 分母 {} · 计数低 {} 位\n",
                v.shift, v.gain, v.rank, v.scale, v.bits
            )
        });
        format!(
            "{} · {} × {} = {} 格全域已检验 · 回看 {} 列\n{formula}\n{extra}单项绝对值 ≤ {}，任意合法求和 ≤ {}（绝对值）。裁切界可用 {}。\n",
            p.program.spec.name,
            p.nx,
            p.nk,
            p.nx * p.nk,
            window(p),
            self.peak,
            i128::from(self.peak) * crate::stream::MAX_ITEMS as i128,
            q.cap
        )
    }
}
// Streaming re-evaluation, also checks the *implicit zeroes*. Memory is
// bounded by 33 source columns regardless of the number of query parameters.
pub(super) fn check(p: &Problem<'_>, doc: &str) -> R<Checked> {
    let proof = Proof::decode(p, doc)?;
    let mut ctx = Cache::new(&[], &[]);
    let mut peak = 0;
    let width = proof.poly.len();
    let mut ring = vec![0i64; width * p.nx];
    let mut cap = true;
    for k in 0..p.nk {
        let mut at = proof.offsets[k] as usize;
        let end = proof.offsets[k + 1] as usize;
        let mut terms = Vec::with_capacity(width);
        if k + 1 >= width && width > 1 {
            for (d, &coeff) in proof.poly.iter().enumerate().skip(1) {
                if coeff != 0 {
                    terms.push((((k - d) % width) * p.nx, coeff))
                }
            }
        }
        let start = (k % width) * p.nx;
        for x in 0..p.nx {
            let f = p.cell(x, k, &mut ctx)?;
            if let Some(l) = &proof.lift {
                l.check_cell(x, k, f)?
            }
            peak = peak.max(f.abs());
            cap &= f == x.min(k) as i64;
            ring[start + x] = f;
            if terms.is_empty() {
                continue;
            }
            let mut v = i128::from(f);
            for &(base, c) in &terms {
                v += i128::from(c) * i128::from(ring[base + x])
            }
            let expected = if at < end && proof.cells[at].0 as usize == x {
                at += 1;
                proof.cells[at - 1].1
            } else {
                0
            };
            if v != i128::from(expected) {
                return Err(format!(
                    "校正反例 x={x}, k={k}，由原式重算为 {v}，证书写 {expected}"
                ));
            }
        }
        if at != end {
            return Err("校正数据未用完".into());
        }
    }
    if proof.cap != cap {
        return Err("裁切界的适用前提与原式不一致".into());
    }
    Ok(Checked {
        proof,
        peak,
        _seal: (),
    })
}
