//! Lower a *pure* factorization to per-lane bounded reductions. The
//! function for each lane may be a short expression, a table, or a new
//! multiply/shift found by search. Replay checks that all emitted functions
//! agree with the certified vectors even if the backend guessed wrong.
use super::super::shape::Shape;
use super::index_proof::Lift;
use std::fmt::Write;

// For truncating arithmetic, x=1 fixes the high bits of the multiplier.
// Candidate numbers come from the concrete values, never a tariff identifier.
fn synth(values: &[i64], lo: i64, span: u64) -> Option<(u16, u32)> {
    if values.len() < 3 || !(2..=255).contains(&span) || values[0] != lo {
        return None;
    }
    let top = values[1] - lo;
    let mut fuel = 400_000usize;
    for shift in (1..=15).rev() {
        if span > ((u16::MAX >> shift) as u64) {
            continue;
        }
        let low = top << shift;
        for m in low..low + (1 << shift) {
            let m = m as u16;
            let mut equal = true;
            for (x, &v) in values.iter().enumerate().skip(2) {
                fuel = fuel.checked_sub(1)?;
                if i64::from((x as u16).wrapping_mul(m) >> shift) != v - lo {
                    equal = false;
                    break;
                }
            }
            if equal {
                return Some((m, shift));
            }
        }
    }
    None
}
pub(super) fn emit(l: &Lift, defs: &mut String) -> (String, String) {
    let r = l.rank;
    let mut info = vec![];
    let mut peak = 0;
    for j in 0..r {
        let values = l.b.iter().skip(j).step_by(r).copied().collect::<Vec<_>>();
        let lo = *values.iter().min().unwrap();
        let span = (*values.iter().max().unwrap() - lo) as u64;
        peak = peak.max(span);
        let f = Shape::infer(&values);
        let expr = if let Shape::Table(_) = f
            && let Some((m, shift)) = synth(&values, lo, span)
        {
            format!("i64::from(x.wrapping_mul({m}u16)>>{shift})")
        } else {
            let code = f.rust("x", values.len(), defs, &format!("AX{j}"));
            format!("({code} - ({lo}i64))")
        };
        info.push((lo, span, expr))
    }
    // Span of the translated lane is nonnegative. Every block fits
    // without modular loss. Even 2^35 * MAX_ITEMS is safe in signed i64.
    let (ty, limit) = if peak <= 255 {
        ("u16", u16::MAX as u64)
    } else if peak <= (u32::MAX as u64) / 32 {
        ("u32", u32::MAX as u64)
    } else {
        ("u64", u64::MAX)
    };
    let capacity = (limit / peak.max(1)).min(65536);
    let block = 1u64 << capacity.ilog2();
    let mut check = String::new();
    let mut init = String::new();
    let mut steps = String::new();
    let mut finish = String::new();
    for (j, (lo, span, expr)) in info.iter().enumerate() {
        writeln!(check,r#"if ({expr})<0 || ({expr})>{span}i64 || ({expr})+({lo}i64)!=l.b[i*{r}+{j}]{{return Err(format!("向量重放反例 x={{i}} 分量 {j}"))}}"#).unwrap();
        writeln!(init, "total[{j}]={lo}i64*data.len() as i64;").unwrap();
        if *span != 0 {
            writeln!(steps, "bin[{j}]=bin[{j}].wrapping_add(({expr}) as {ty});").unwrap();
            writeln!(finish, "total[{j}]+=bin[{j}] as i64;").unwrap()
        }
    }
    let method = format!(
        r#"
    #[inline(always)] fn totals(&self,_l:index::Layout<'_>,data:&[u16])->[i64;6]{{
        let mut total=[0i64;6];{init}
        let mut add=|part:&[u16]|{{
            let mut bin=[0{ty};6];
            for &x in part{{ {steps} }}
            {finish}
        }};
        let (blocks,tail)=data.as_chunks::<{block}>();
        for part in blocks{{add(part)}} add(tail);total
    }}
"#
    );
    let verify = format!(
        r#"
    let l=b.lift.unwrap();
    for i in 0..b.nx{{let x=i as u16;{check}}}
"#
    );
    (method, verify)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_shorthand_must_match_the_whole_axis() {
        let mut count = 0;
        for p in 3..=20 {
            let mut a = (0..256).map(|x| x % p - 37).collect::<Vec<i64>>();
            if let Some((m, s)) = synth(&a, -37, (p - 1) as u64) {
                count += 1;
                for (i, &v) in a.iter().enumerate() {
                    assert_eq!(i64::from((i as u16).wrapping_mul(m) >> s), v + 37)
                }
                a[201] += 1;
                assert!(synth(&a, -37, (p - 1) as u64).is_none());
            }
        }
        assert!(count > 4)
    }
}
