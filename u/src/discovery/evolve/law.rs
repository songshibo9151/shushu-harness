// A newly proposed law is data. Offsets are signed differences from
// today's k, not absolute input values. An offset t denotes L^(-t).
// For every admissible translation:
//   D*A[k] + sum s[t]*A[k+t] = sum q[t]*R[k+t],  R=P(L)*A.
use std::fmt::Write as _;
const LIMIT: i32 = 96;
const MAX_NUM: u64 = 1_048_576;
type Term = (i32, i64);
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Law {
    pub den: i64,
    pub terms: Vec<Term>,
    pub rhs: Vec<Term>,
}
impl Law {
    #[allow(dead_code)]
    pub fn explain(&self) -> String {
        fn pieces(name: &str, v: &[Term], mut out: String) -> String {
            for &(t, c) in v {
                if c < 0 {
                    out += " − "
                } else if !out.is_empty() {
                    out += " + "
                }
                if c.unsigned_abs() != 1 {
                    write!(out, "{}·", c.unsigned_abs()).unwrap()
                }
                out += name;
                out += "[k";
                if t != 0 {
                    write!(out, "{t:+}").unwrap()
                }
                out += "]";
            }
            out.trim().to_owned()
        }
        let lhs = pieces(
            "A",
            &self.terms,
            pieces("A", &[(0, self.den)], String::new()),
        );
        let rhs = pieces("R", &self.rhs, String::new());
        format!("{lhs} = {rhs}")
    }
    pub fn encode(&self) -> String {
        let mut s = format!("L5|{}", self.den);
        for a in [&self.terms, &self.rhs] {
            s.push('|');
            for (i, (d, c)) in a.iter().enumerate() {
                if i > 0 {
                    s.push(',')
                }
                write!(s, "{d}:{c}").unwrap();
            }
        }
        s
    }
    #[allow(dead_code)]
    pub fn parse(line: &str, poly: &[i64], nk: usize, width: usize) -> Result<Self, String> {
        fn terms(s: &str) -> Option<Vec<Term>> {
            s.split(',')
                .map(|part| {
                    let (a, b) = part.split_once(':')?;
                    Some((a.parse().ok()?, b.parse().ok()?))
                })
                .collect()
        }
        if line.len() > 4096 {
            return Err("运行规律过长".into());
        }
        let mut it = line.split('|');
        let mut read = || -> Option<Law> {
            if it.next()? != "L5" {
                return None;
            }
            let law = Law {
                den: it.next()?.parse().ok()?,
                terms: terms(it.next()?)?,
                rhs: terms(it.next()?)?,
            };
            if it.next().is_some() {
                return None;
            }
            Some(law)
        };
        let a = read().ok_or("运行规律格式有误")?;
        if !a.valid(poly, nk, width) || a.encode() != line {
            return Err("运行规律未通过卷积、窗口或整数范围检验".into());
        }
        Ok(a)
    }
    // Tiny proof checker. Independent of fitting and polynomial division.
    pub fn valid(&self, p: &[i64], nk: usize, width: usize) -> bool {
        if p.len() < 2
            || p.len() > 33
            || self.terms.is_empty()
            || self.terms.len() > width.min(16)
            || self.rhs.is_empty()
            || self.rhs.len() > 97
            || !(1..=MAX_NUM as i64).contains(&self.den)
        {
            return false;
        }
        let mut balance = [0i128; 193];
        balance[96] = -(self.den as i128);
        let (mut left, mut right) = (0, 0);
        for (index, list) in [&self.terms, &self.rhs].into_iter().enumerate() {
            let mut prev = None;
            for &(t, c) in list {
                if !(-LIMIT..=LIMIT).contains(&t)
                    || c == 0
                    || c.unsigned_abs() > MAX_NUM
                    || prev.is_some_and(|v| t <= v)
                {
                    return false;
                }
                prev = Some(t);
                right = right.max(t);
                if index == 0 {
                    if t == 0 {
                        return false;
                    }
                    left = left.min(t);
                    balance[(t + LIMIT) as usize] -= i128::from(c)
                } else {
                    let low = t - (p.len() as i32 - 1);
                    if low < -LIMIT {
                        return false;
                    }
                    left = left.min(low);
                    for (j, &weight) in p.iter().enumerate() {
                        balance[(t + LIMIT) as usize - j] += i128::from(c) * i128::from(weight)
                    }
                }
            }
        }
        ((right - left) as usize) < nk && right - left <= LIMIT && balance.iter().all(|v| *v == 0)
    }
}
fn gcd(mut a: i128, mut b: i128) -> i128 {
    while b != 0 {
        (a, b) = (b, a % b)
    }
    a
}
fn normalize(a: &mut [i128]) -> Option<()> {
    let mut d = 0;
    for v in a.iter() {
        d = gcd(d, v.checked_abs()?);
    }
    if d > 1 {
        for v in a {
            *v /= d
        }
    }
    Some(())
}
// A single repeated unit root lets the searcher specialize its own linear
// solver. Interpolate the annihilated polynomial at the missing column,
// allowing arbitrary unequal spacings. A negative root alternates signs.
// Neither this shortcut nor the full elimination can bypass the
// coefficient-wise obligation Q*P=S below.
pub(super) fn interpolate(p: &[i64], keys: &[i32]) -> Option<Vec<i128>> {
    let d = p.len() - 1;
    if d > 6 || d > keys.len() {
        return None;
    }
    let sign = p[1].signum();
    if !(1..=d).all(|i| p[i] * i as i64 == sign * p[i - 1] * (d + 1 - i) as i64) {
        return None;
    }
    let mut v = vec![0i128; keys.len() + 1];
    let mut den = 1i128;
    for (i, &x) in keys[..d].iter().enumerate() {
        let mut num = -1i128;
        let mut div = 1i128;
        for (j, &y) in keys[..d].iter().enumerate() {
            if i != j {
                num *= -i128::from(y);
                div *= i128::from(x - y)
            }
        }
        if div == 0 {
            return None;
        }
        if sign > 0 && x % 2 != 0 {
            num = -num
        }
        let g = gcd(num.abs(), div.abs());
        num = num / g * div.signum();
        div = div.abs() / g;
        let next = den.checked_mul(div / gcd(den, div))?;
        for t in &mut v[..i] {
            *t = t.checked_mul(next / den)?
        }
        v[i] = num.checked_mul(next / div)?;
        den = next
    }
    v[keys.len()] = den;
    Some(v)
}
// Remainders of the monomials modulo P are vectors. Insert earlier
// observations incrementally, then reduce the requested column. A zero
// remainder yields a relation; the fitted coefficients are never trusted.
pub(super) fn relation(p: &[i64], keys: &[i32]) -> Option<Vec<i128>> {
    let degree = p.len() - 1;
    let hi = keys.iter().copied().max()?.max(0);
    let lo = keys.iter().copied().min()?.min(0);
    let n = keys.len() + 1;
    let mut powers = vec![vec![0i128; degree]];
    powers[0][0] = 1;
    for i in 0..(hi - lo) as usize {
        let v = &powers[i];
        let lead = v[degree - 1].checked_mul(i128::from(p[degree]))?;
        let mut next = vec![0i128; degree];
        for j in 0..degree {
            let prev = if j == 0 { 0 } else { v[j - 1] };
            next[j] = prev.checked_sub(lead.checked_mul(i128::from(p[j]))?)?;
        }
        powers.push(next);
    }
    let mut pivots: Vec<Option<Vec<i128>>> = vec![None; degree];
    for (i, t) in keys.iter().copied().chain([0]).enumerate() {
        let mut row = powers[(hi - t) as usize].clone();
        row.resize(degree + n, 0);
        row[degree + i] = 1;
        let mut independent = false;
        for col in 0..degree {
            let v = row[col];
            if v == 0 {
                continue;
            }
            let Some(b) = &pivots[col] else {
                pivots[col] = Some(row.clone());
                independent = true;
                break;
            };
            for j in col..row.len() {
                row[j] = row[j]
                    .checked_mul(b[col])?
                    .checked_sub(b[j].checked_mul(v)?)?;
            }
            normalize(&mut row[col..])?;
        }
        if !independent && i + 1 == n {
            let mut sol = row[degree..].to_vec();
            normalize(&mut sol)?;
            if *sol.last()? < 0 {
                for v in &mut sol {
                    *v = v.checked_neg()?;
                }
            }
            return Some(sol);
        }
    }
    None
}
fn divide(p: &[i64], den: i64, terms: Vec<Term>) -> Option<Law> {
    let lo = terms.first()?.0.min(0);
    let hi = terms.last()?.0.max(0);
    let mut a = vec![0i128; (hi - lo + 1) as usize];
    a[(hi) as usize] = den.into();
    for &(t, c) in &terms {
        a[(hi - t) as usize] = i128::from(c)
    }
    let mut rhs = vec![];
    for start in 0..a.len() {
        let scale = a[start];
        if scale == 0 {
            continue;
        }
        if scale.unsigned_abs() > MAX_NUM as u128 || start + p.len() > a.len() {
            return None;
        }
        rhs.push((hi - start as i32, scale as i64));
        for (i, &c) in p.iter().enumerate() {
            a[start + i] -= scale * i128::from(c)
        }
    }
    rhs.reverse();
    Some(Law { den, terms, rhs })
}
pub fn invent(p: &[i64], nk: usize, width: usize, offsets: &[i32]) -> Option<Law> {
    if p.len() < 2
        || p.len() > 33
        || offsets.is_empty()
        || offsets.len() > width.min(16)
        || offsets.iter().any(|x| *x == 0 || x.unsigned_abs() > 48)
    {
        return None;
    }
    let mut sol = interpolate(p, offsets).or_else(|| relation(p, offsets))?;
    let den = i64::try_from(sol.pop()?).ok()?;
    let mut terms: Vec<Term> = vec![];
    for (&k, c) in offsets.iter().zip(sol) {
        if c != 0 {
            terms.push((k, i64::try_from(c).ok()?))
        }
    }
    terms.sort_unstable();
    let law = divide(p, den, terms)?;
    law.valid(p, nk, width).then_some(law)
}
