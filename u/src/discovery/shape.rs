//! Lossless code selection for finite integer functions. Any compressed
//! representation is replayed on the entire axis before it is emitted.
#[derive(Clone, Debug)]
pub enum Shape {
    Constant(i64),
    Clip(u16),
    Clamp(u16, u16),
    Poly(i64, i64, i64), // Newton forward differences
    Hinge(i64, i64, i64, i64),
    Window(usize, usize, i64, i64),
    Table(Vec<i64>),
}
impl Shape {
    pub fn infer(values: &[i64]) -> Self {
        let n = values.len();
        let c = values[0];
        if values.iter().all(|&a| a == c) {
            return Self::Constant(c);
        }
        let valid = |s: &Self| {
            values
                .iter()
                .enumerate()
                .all(|(x, &v)| s.at(x) == i128::from(v))
        };
        if let Ok(t) = u16::try_from(values[n - 1]) {
            let clip = Self::Clip(t);
            if valid(&clip) {
                return if usize::from(t) + 1 == n {
                    Self::Poly(0, 1, 0)
                } else {
                    clip
                };
            }
        }
        let first = values.iter().position(|&v| v != c).unwrap();
        let last = values.iter().rposition(|&v| v != c).unwrap();
        let window = Self::Window(first, last, c, values[first]);
        if n > 3 && valid(&window) {
            return window;
        }
        if c == 0
            && let (Ok(lo), Ok(hi)) = (u16::try_from(values[1]), u16::try_from(values[n - 1]))
            && lo > 1
            && hi > lo
        {
            let clamp = Self::Clamp(lo, hi);
            if valid(&clamp) {
                return clamp;
            }
        }
        // Accepted tables are bounded by the checker's i64 / MAX_ITEMS.
        let slope = values[1] - c;
        let d = values.get(2).map_or(0, |a| a - values[1] - slope);
        let poly = Self::Poly(c, slope, d);
        if valid(&poly) {
            return poly;
        }
        if let Some((i, w)) = values
            .windows(2)
            .enumerate()
            .find(|(_, w)| w[1] - w[0] != slope)
        {
            let hinge = Self::Hinge(c, slope, w[1] - w[0] - slope, i as i64);
            if valid(&hinge) {
                return hinge;
            }
        }
        for period in 2..=64.min(n / 2) {
            if values[period..].iter().zip(values).all(|(a, b)| a == b) {
                return Self::Table(values[..period].to_vec());
            }
        }
        Self::Table(values.to_vec())
    }
    fn at(&self, x: usize) -> i128 {
        let v = x as i128;
        match self {
            Self::Constant(c) => i128::from(*c),
            Self::Window(lo, hi, a, b) => {
                i128::from(if (*lo..=*hi).contains(&x) { *b } else { *a })
            }
            Self::Clip(t) => v.min(i128::from(*t)),
            Self::Clamp(lo, hi) => {
                if x == 0 {
                    0
                } else {
                    v.clamp(i128::from(*lo), i128::from(*hi))
                }
            }
            Self::Poly(a, b, c) => {
                i128::from(*a) + i128::from(*b) * v + i128::from(*c) * v * (v - 1) / 2
            }
            Self::Hinge(a, b, c, t) => {
                i128::from(*a) + i128::from(*b) * v + i128::from(*c) * (v - i128::from(*t)).max(0)
            }
            Self::Table(tab) => i128::from(tab[x % tab.len()]),
        }
    }
    pub fn pretty(&self, x: &str) -> String {
        match self {
            Self::Constant(c) => format!("{c}"),
            Self::Clip(t) => format!("min({x}, {t})"),
            Self::Clamp(lo, hi) => format!("若({x}=0, 0, min({hi}, max({lo}, {x})))"),
            Self::Poly(a, b, c) => {
                let mut parts = vec![];
                let mut push = |v: i64, label: String| {
                    if v == 0 {
                        return;
                    }
                    let sign = if v < 0 {
                        "−"
                    } else if parts.is_empty() {
                        ""
                    } else {
                        "+"
                    };
                    let number = if v.abs() == 1 && !label.is_empty() {
                        String::new()
                    } else {
                        v.abs().to_string()
                    };
                    parts.push(format!("{sign}{number}{label}"))
                };
                if c % 2 == 0 {
                    push(c / 2, format!("{x}²"));
                    push(b - c / 2, x.into())
                } else {
                    push(*c, format!("C({x},2)"));
                    push(*b, x.into())
                }
                push(*a, String::new());
                parts.join(" ")
            }
            Self::Hinge(0, 0, 1, t) => format!("max(0,{x}−{t})"),
            Self::Hinge(a, b, c, t) => {
                let mut s = Vec::new();
                if *a != 0 {
                    s.push(a.to_string())
                }
                if *b != 0 {
                    s.push(format!("{b}·{x}"))
                }
                s.push(format!("{c}·max(0,{x}−{t})"));
                s.join(" + ").replace(" + -", " − ")
            }
            Self::Window(lo, hi, a, b) => {
                let cond = if lo == hi {
                    format!("{x}={lo}")
                } else {
                    format!("{lo}≤{x}≤{hi}")
                };
                if *a == 0 && *b == 1 {
                    format!("[{cond}]")
                } else {
                    format!("若({cond},{b},{a})")
                }
            }
            Self::Table(tab) if tab.len() <= 64 && tab.windows(2).all(|w| w[1] == w[0] + 1) => {
                let s = format!("{x} mod {}", tab.len());
                if tab[0] == 0 {
                    s
                } else {
                    format!("({s}) + {}", tab[0]).replace("+ -", "− ")
                }
            }
            Self::Table(tab) if tab.len() <= 12 => format!("{tab:?}[{x} mod {}]", tab.len()),
            Self::Table(tab) => format!("表[{x} mod {}]", tab.len()),
        }
    }
    pub fn rust(&self, x: &str, size: usize, defs: &mut String, tag: &str) -> String {
        match self {
            Self::Constant(c) => format!("({c}i64)"),
            Self::Clamp(lo, hi) => {
                format!("(if {x}==0{{0i64}}else{{i64::from({x}.clamp({lo}u16,{hi}u16))}})")
            }
            Self::Window(lo, hi, a, b) => {
                let cond = if lo == hi {
                    format!("{x}=={lo}")
                } else if *hi + 1 == size {
                    format!("{x}>={lo}")
                } else {
                    format!("({lo}..={hi}).contains(&{x})")
                };
                format!("(if {cond}{{ {b}i64 }}else{{ {a}i64 }})")
            }
            Self::Clip(t) => {
                if *t as usize + 1 >= size {
                    format!("i64::from({x})")
                } else {
                    format!("i64::from({x}.min({t}u16))")
                }
            }
            Self::Poly(0, 1, 0) => format!("i64::from({x})"),
            Self::Poly(0, 1, 2) => format!("(i64::from({x})*i64::from({x}))"),
            Self::Hinge(0, 0, 1, t) => format!("i64::from({x}.saturating_sub({t}u16))"),
            Self::Poly(a, b, c) => {
                let top = (size - 1) as i128;
                let bound = i128::from(*a).abs()
                    + i128::from(*b).abs() * top
                    + i128::from(*c).abs() * top * top;
                let ty = if bound <= i128::from(i64::MAX) {
                    "i64"
                } else {
                    "i128"
                };
                format!(
                    "({{let t={ty}::from({x}); {a}{ty}+({b}{ty})*t+({c}{ty})*t*(t-1)/2 }} as i64)"
                )
            }
            // The i128 intermediate is ample, even for the longest axis.
            Self::Hinge(a, b, c, t) => format!(
                "({{let z=i128::from({x});{a}i128+({b}i128)*z+({c}i128)*(z-{t}i128).max(0)}} as i64)"
            ),
            Self::Table(v) if v.len() <= 64 && v.windows(2).all(|w| w[1] == w[0] + 1) => {
                format!("(i64::from({x}%{}u16)+({}i64))", v.len(), v[0])
            }
            Self::Table(v) => {
                defs.push_str(&format!("static {tag}:[i64;{}]={v:?};\n", v.len()));
                let index = if v.len() == size {
                    format!("{x} as usize")
                } else {
                    format!("({x} as usize)%{}", v.len())
                };
                format!("{tag}[{index}]")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compression_is_lossless() {
        for n in [1, 2, 3, 13, 127, 4097] {
            for mode in 0..7 {
                let v: Vec<i64> = (0..n)
                    .map(|x| match mode {
                        0 => -5,
                        1 => x.min(19),
                        2 => x * (x - 1) / 2,
                        3 => 7 * x - 88,
                        4 => -19 * x + ((x - 37).max(0)) * 17,
                        5 => x % 7,
                        _ => x * x % 67,
                    })
                    .collect();
                let shape = Shape::infer(&v);
                for (x, &y) in v.iter().enumerate() {
                    assert_eq!(shape.at(x), i128::from(y))
                }
            }
        }
    }
}
