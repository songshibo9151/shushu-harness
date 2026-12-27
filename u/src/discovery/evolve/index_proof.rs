//! Optional second factorization. No reliance on the location or frequency
//! of observed residuals, the learned grammar, or the producer's pivots.
use super::super::{COEFF, MAX_ITEMS, RANK};
use super::{R, index::Layout};
use std::fmt::Write;

#[derive(Clone, Debug)]
pub(super) struct Lift {
    pub shift: i32,
    pub scale: i64,
    pub gain: i64,
    pub weights: Vec<u16>,
    pub a: Vec<i64>,
    pub b: Vec<i64>,
    pub rank: usize,
    pub bits: u32,
    pub narrow: bool,
    pub uniform: bool,
    pub constant_row: bool,
}
impl Lift {
    pub fn layout(&self) -> Layout<'_> {
        Layout {
            shift: self.shift,
            scale: self.scale,
            gain: self.gain,
            weights: &self.weights,
            a: &self.a,
            b: &self.b,
            rank: self.rank,
            bits: self.bits,
            narrow: self.narrow,
            uniform: self.uniform,
            constant_row: self.constant_row,
        }
    }
    pub fn write(&self, s: &mut String) {
        writeln!(
            s,
            "lift {} {} {} {}",
            self.shift, self.scale, self.gain, self.rank
        )
        .unwrap();
        fn vector(s: &mut String, name: &str, v: &[impl std::fmt::Display]) {
            s.push_str(name);
            for item in v {
                write!(s, " {item}").unwrap()
            }
            s.push('\n')
        }
        vector(s, "w", &self.weights);
        vector(s, "a", &self.a);
        vector(s, "b", &self.b);
    }
    pub fn parse(
        rows: &mut std::iter::Peekable<std::str::Lines<'_>>,
        nx: usize,
        nk: usize,
    ) -> R<Option<Self>> {
        if !rows.peek().is_some_and(|r| r.starts_with("lift ")) {
            return Ok(None);
        }
        fn vector<T: std::str::FromStr>(s: Option<&str>, name: &str, n: usize) -> R<Vec<T>> {
            let mut parts = s.ok_or("缺少分解向量")?.split_ascii_whitespace();
            if parts.next() != Some(name) {
                return Err("分解向量名错误".into());
            }
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                let x = parts
                    .next()
                    .and_then(|s| s.parse().ok())
                    .ok_or("分解向量缺项或超界")?;
                v.push(x);
            }
            if parts.next().is_some() {
                return Err("分解向量过长".into());
            }
            Ok(v)
        }
        let t = vector::<i64>(rows.next(), "lift", 4)?;
        let rank = usize::try_from(t[3]).map_err(|_| "秩非法")?;
        if rank > RANK || t[0].unsigned_abs() > 65535 {
            return Err("分解形状超界".into());
        }
        let mut result = Self {
            shift: t[0] as i32,
            scale: t[1],
            gain: t[2],
            rank,
            weights: vector(rows.next(), "w", nx)?,
            a: vector(rows.next(), "a", nk * rank)?,
            b: vector(rows.next(), "b", nx * rank)?,
            bits: 0,
            narrow: false,
            uniform: false,
            constant_row: false,
        };
        result.prepare(nx, nk)?;
        Ok(Some(result))
    }
    pub fn prepare(&mut self, nx: usize, nk: usize) -> R<()> {
        if self.rank > RANK
            || self.shift.unsigned_abs() > 65535
            || self.weights.len() != nx
            || self.a.len() != nk * self.rank
            || self.b.len() != nx * self.rank
            || !(1..=COEFF).contains(&self.scale)
            || self.gain.unsigned_abs() > COEFF as u64
            || self
                .a
                .iter()
                .chain(&self.b)
                .any(|v| v.unsigned_abs() > COEFF as u64)
        {
            return Err("分解系数、长度或分母越界".into());
        }
        let n = MAX_ITEMS as u128;
        let cap = u128::from(*self.weights.iter().max().ok_or("缺少权重")?) * n;
        if (cap == 0) != (self.gain == 0) || self.gain == 0 && self.shift != 0 {
            return Err("权重和增益不一致".into());
        }
        self.bits = u128::BITS - cap.leading_zeros();
        let bound = self
            .weights
            .iter()
            .enumerate()
            .map(|(x, &w)| u128::from(w) * n * (1 + ((x as u128) << self.bits)))
            .max()
            .unwrap();
        if bound > u128::from(u64::MAX) {
            return Err("两个前缀量无法无损合并".into());
        }
        let size = |a: &[i64], i| {
            a.iter()
                .skip(i)
                .step_by(self.rank)
                .map(|v| v.unsigned_abs() as u128)
                .max()
                .unwrap_or(0)
        };
        let dot = (0..self.rank)
            .map(|i| size(&self.a, i) * size(&self.b, i))
            .sum::<u128>()
            * n;
        let extra = u128::from(self.gain.unsigned_abs()) * cap * 131070;
        self.narrow = dot + extra <= i64::MAX as u128;
        self.uniform = self.weights.iter().all(|&w| w == 1);
        self.constant_row = self.rank == 1 && self.b.iter().all(|&t| t == 1);
        Ok(())
    }
    pub fn check_cell(&self, x: usize, k: usize, f: i64) -> R<()> {
        let shift = i128::from(self.shift);
        let hinge = (k as i128 - x as i128 - shift).max(0)
            * i128::from(self.weights[x])
            * i128::from(self.gain);
        let mut delta = i128::from(self.scale) * (i128::from(f) - hinge);
        for j in 0..self.rank {
            delta -= i128::from(self.a[k * self.rank + j]) * i128::from(self.b[x * self.rank + j]);
        }
        if delta != 0 {
            return Err(format!("分解反例 x={x}, k={k}，等式相差 {delta}"));
        }
        Ok(())
    }
}
