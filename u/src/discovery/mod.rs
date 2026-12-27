//! Verified, finite-domain synthesis for separable integer folds.
//! Search produces untrusted data. Only the checker creates a Checked plan.
use crate::runtime;
use crate::{
    Expr, Metric, Node, Op, Program, plan,
    runtime::{Cache, Domain, Fault},
    stream::{Key, MAX_ITEMS},
};

mod certificate;
mod check;
mod code;
mod driver;
pub mod evolve;
mod inference;
mod machine;
mod rewrite;
use inference::Grid;
mod search;
mod shape;
mod smt;
use certificate::{Candidate, Factor};
use check::Checked;
pub use driver::{Action, dispatch, requested};

type R<T> = Result<T, String>;
const RANK: usize = 6;
const GRID_LIMIT: usize = 4096 * 4097;
const COEFF: i64 = 1 << 34;
const MAX_TERM: i64 = i64::MAX / MAX_ITEMS as i64;

struct Problem<'s> {
    source: &'s str,
    program: Program,
    term: Option<Expr>,
    slot: usize,
    param: usize,
    goal: Option<usize>,
    nx: usize,
    nk: usize,
}
fn cost(e: &Expr) -> usize {
    if let Node::Apply(_, a) = &e.kind {
        1 + a.iter().map(cost).sum::<usize>()
    } else {
        1
    }
}
impl<'s> Problem<'s> {
    fn parse(source: &'s str) -> R<Self> {
        let (program, term) = crate::syntax::read(source, true)?;
        let spec = &program.spec;
        let series = spec.series.as_ref().ok_or("发现需要一个有界集合")?;
        if spec.documents
            || !program.tasks.is_empty()
            || program
                .guards
                .iter()
                .chain(program.checks.iter())
                .any(|(e, _)| e.has_measure())
        {
            return Err(
                "发现仅支持单任务、无查行的纯聚合。先把求和结果绑定到知或行，再引用它做验".into(),
            );
        }
        let mut folds = program
            .bindings
            .iter()
            .enumerate()
            .filter(|(_, b)| b.expr.has_measure());
        let (slot, b) = folds.next().ok_or("没有可发现的求和")?;
        if folds.next().is_some() {
            return Err("一次发现只允许一个求和".into());
        }
        let (fold, goal) = match &b.expr.kind {
            Node::Apply(Op::Ge, a) if matches!(a[1].kind,Node::Ref(j) if j<spec.fields.len()) => {
                let Node::Ref(j) = a[1].kind else {
                    unreachable!()
                };
                (&a[0].kind, Some(j))
            }
            other => (other, None),
        };
        let Node::Measure(Metric::Capped, 0) = fold else {
            return Err("请使用 求和(函数(集合,参数)) 或 求和(函数(集合,参数)) >= 需求，函数为最小或逐项定义".into());
        };
        let [Key::Field(param)] = *series.keys.as_slice() else {
            return Err("参数须直接引用一个从 0 开始的整数输入".into());
        };
        let Domain::Num(0, max) = spec.fields[param].domain else {
            return Err("参数须声明为 0..上限".into());
        };
        let nx = usize::from(series.max) + 1;
        let nk = max as usize + 1;
        if nx * nk > GRID_LIMIT || nx * nk * term.as_ref().map_or(1, cost) > 600_000_000 {
            return Err(format!(
                "逐项检验超过预算，最多 {GRID_LIMIT} 格及 6 亿次表达式操作。请缩小声明范围"
            ));
        }
        Ok(Self {
            source,
            program,
            term,
            slot,
            param,
            goal,
            nx,
            nk,
        })
    }
    fn value(&self, x: usize, k: usize, ctx: &mut Cache<'_>) -> Result<i64, Fault> {
        match &self.term {
            None => Ok(x.min(k) as i64),
            Some(t) => plan::eval(t, &[x as i64, k as i64], ctx),
        }
    }
    fn cell(&self, x: usize, k: usize, ctx: &mut Cache<'_>) -> R<i64> {
        let v = self
            .value(x, k, ctx)
            .map_err(|e| format!("反例 x={x}, k={k}，原式{e}"))?;
        if v.unsigned_abs() > MAX_TERM as u64 {
            return Err(format!(
                "反例 x={x}, k={k}，单项 {v} 重复至 {MAX_ITEMS} 项会溢出 i64"
            ));
        }
        Ok(v)
    }
    fn threshold_abs(&self) -> i128 {
        let Some(t) = self.goal else { return 0 };
        let Domain::Num(l, h) = self.program.spec.fields[t].domain else {
            unreachable!()
        };
        i128::from(l).abs().max(i128::from(h).abs())
    }
}

/// Replay an untrusted proof from a clean source parse. The two executables
/// share this checker. The additional SMT export has an independent encoding.
pub fn recheck(source: &str, certificate: &str, as_smt: bool) -> Result<String, String> {
    let p = Problem::parse(source)?;
    let proof = check::verify(&p, Candidate::decode(&p, certificate)?)?;
    if as_smt {
        Ok(smt::export(&proof))
    } else {
        Ok(proof.explain() + &proof.conclusion())
    }
}

#[cfg(test)]
mod tests;
