//! A proof object contains only integers, dimensions and the original source.
//! There is no executable payload, timing, event log, seed or training record.
use super::{Problem, R, RANK};
use std::{fmt::Write as _, str::SplitAsciiWhitespace};

#[derive(Debug, Clone)]
pub(super) struct Factor {
    pub b: Vec<i64>, // item feature
    pub a: Vec<i64>, // per-query coefficient
}
#[derive(Debug, Clone)]
pub(super) struct Candidate {
    pub scale: i64,
    pub terms: Vec<Factor>,
    pub residual: Vec<[i64; 2]>, // inclusive per-key interval, in scaled units
    pub unseen: Vec<[i64; 2]>,   // inclusive per-key range of scale*f
    pub minor: Vec<(usize, usize)>,
}
impl Candidate {
    pub fn zero(nk: usize) -> Self {
        Self {
            scale: 1,
            terms: vec![],
            residual: vec![[0; 2]; nk],
            unseen: vec![[0; 2]; nk],
            minor: vec![],
        }
    }
    pub fn exact(&self) -> bool {
        self.residual.iter().all(|r| *r == [0, 0])
    }
    pub fn dot(&self, x: usize, k: usize) -> i128 {
        self.terms
            .iter()
            .map(|t| i128::from(t.b[x]) * i128::from(t.a[k]))
            .sum()
    }
    pub fn encode(&self, p: &Problem<'_>) -> String {
        let mut doc = format!("U4-PROOF-1 {}\n{}\n", p.source.len(), p.source);
        writeln!(
            doc,
            "grid {} {} scale {} factors {}",
            p.nx,
            p.nk,
            self.scale,
            self.terms.len()
        )
        .unwrap();
        fn line(doc: &mut String, label: &str, seq: impl Iterator<Item = i64>) {
            doc.push_str(label);
            for n in seq {
                write!(doc, " {n}").unwrap()
            }
            doc.push('\n')
        }
        for t in &self.terms {
            line(&mut doc, "B", t.b.iter().copied());
            line(&mut doc, "A", t.a.iter().copied());
        }
        line(
            &mut doc,
            "residual",
            self.residual.iter().flatten().copied(),
        );
        line(&mut doc, "unseen", self.unseen.iter().flatten().copied());
        writeln!(doc, "minor {}", self.minor.len()).unwrap();
        for &(x, k) in &self.minor {
            writeln!(doc, "{x} {k}").unwrap()
        }
        doc.push_str("end\n");
        doc
    }
    pub fn decode(p: &Problem<'_>, doc: &str) -> R<Self> {
        let (head, rest) = doc.split_once('\n').ok_or("证书缺少头部")?;
        if head != format!("U4-PROOF-1 {}", p.source.len()) {
            return Err("证书格式或绑定的源码长度不符".into());
        }
        let mut tokens = rest
            .strip_prefix(p.source)
            .and_then(|s| s.strip_prefix('\n'))
            .ok_or("源码与证书逐字节不符，请重新发现")?
            .split_ascii_whitespace();
        fn word(r: &mut SplitAsciiWhitespace<'_>, label: &str) -> R<()> {
            if r.next() != Some(label) {
                Err(format!("证书结构不符，期待 {label}"))
            } else {
                Ok(())
            }
        }
        fn number<T: std::str::FromStr>(r: &mut SplitAsciiWhitespace<'_>) -> R<T> {
            r.next()
                .and_then(|w| w.parse().ok())
                .ok_or_else(|| "证书缺少有效整数".into())
        }
        let t = &mut tokens;
        word(t, "grid")?;
        if number::<usize>(t)? != p.nx || number::<usize>(t)? != p.nk {
            return Err("证书维度不符".into());
        }
        word(t, "scale")?;
        let scale = number(t)?;
        word(t, "factors")?;
        let count: usize = number(t)?;
        if count > RANK {
            return Err("因子数超过预算".into());
        }
        let mut terms = vec![];
        for _ in 0..count {
            word(t, "B")?;
            let b = (0..p.nx).map(|_| number(t)).collect::<R<_>>()?;
            word(t, "A")?;
            let a = (0..p.nk).map(|_| number(t)).collect::<R<_>>()?;
            terms.push(Factor { a, b })
        }
        let mut pairs = |label| -> R<Vec<[i64; 2]>> {
            word(t, label)?;
            (0..p.nk).map(|_| Ok([number(t)?, number(t)?])).collect()
        };
        let residual = pairs("residual")?;
        let unseen = pairs("unseen")?;
        word(t, "minor")?;
        let size: usize = number(t)?;
        if size > RANK + 1 {
            return Err("子式过大".into());
        }
        let minor = (0..size)
            .map(|_| Ok((number(t)?, number(t)?)))
            .collect::<R<_>>()?;
        word(t, "end")?;
        if t.next().is_some() {
            return Err("证书末尾有多余数据".into());
        }
        Ok(Self {
            terms,
            scale,
            residual,
            unseen,
            minor,
        })
    }
}
