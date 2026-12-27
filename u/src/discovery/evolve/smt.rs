//! Independent, inspectable induction steps. The source-specific scalar
//! obligation (including every zero) is discharged by the finite checker.
use super::{law::Law, proof::Checked};
use std::fmt::Write;

fn mul(c: i64, v: &str) -> String {
    if c < 0 {
        format!("(* (- {}) {v})", c.unsigned_abs())
    } else {
        format!("(* {c} {v})")
    }
}
fn query(out: &mut String, label: &str, premises: &str, test: &str) {
    writeln!(
        out,
        "(echo \"{label}\")\n(push)\n{premises}\n(assert (not {test}))\n(check-sat)\n(pop)"
    )
    .unwrap();
}
pub(super) fn instance(c: &Checked, law: &Law) -> String {
    let mut out = String::from("(set-logic QF_LIA)\n");
    let name = |i: i32| format!("a{}", i + 96);
    for i in -96..=96 {
        writeln!(out, "(declare-const {} Int)", name(i)).unwrap()
    }
    let mut lhs = vec![mul(law.den, &name(0))];
    for &(t, v) in &law.terms {
        lhs.push(mul(v, &name(t)))
    }
    let mut rhs = vec![];
    for &(t, v) in &law.rhs {
        let expansion = c
            .proof
            .poly
            .iter()
            .enumerate()
            .filter(|&(_, x)| *x != 0)
            .map(|(i, &x)| mul(x, &name(t - i as i32)))
            .collect::<Vec<_>>()
            .join(" ");
        rhs.push(mul(v, &format!("(+ {expansion})")));
    }
    query(
        &mut out,
        "translated-law",
        "",
        &format!("(= (+ {}) (+ 0 {}))", lhs.join(" "), rhs.join(" ")),
    );
    query(
        &mut out,
        "integral-answer",
        "",
        &format!(
            "(and (= (mod (- (+ 0 {}) (+ 0 {})) {}) 0) (= (div (- (+ 0 {}) (+ 0 {})) {}) {}))",
            rhs.join(" "),
            lhs[1..].join(" "),
            law.den,
            rhs.join(" "),
            lhs[1..].join(" "),
            law.den,
            name(0)
        ),
    );
    out
}
pub(super) fn export(c: &Checked) -> String {
    let mut out = String::from(include_str!("laws.smt2"));
    let p = &c.proof.poly;
    let mut terms = vec![];
    let mut more = vec![];
    let mut joined = vec![];
    for (i, &v) in p.iter().enumerate() {
        writeln!(out, "(declare-const a{i} Int)\n(declare-const b{i} Int)").unwrap();
        terms.push(mul(v, &format!("a{i}")));
        more.push(mul(v, &format!("b{i}")));
        joined.push(mul(v, &format!("(+ a{i} b{i})")));
    }
    if p.len() > 1 {
        query(
            &mut out,
            "sum-distribution",
            "",
            &format!(
                "(= (+ {}) (+ (+ {}) (+ {})))",
                joined.join(" "),
                terms.join(" "),
                more.join(" ")
            ),
        );
        query(
            &mut out,
            "integrate",
            "",
            &format!(
                "(= a0 (- (+ {}) (+ 0 {})))",
                terms.join(" "),
                terms[1..].join(" ")
            ),
        );
    }
    if let Some(l) = &c.proof.lift {
        writeln!(out,"(define-fun liftScale () Int {})\n(define-fun liftGain () Int {})\n(define-fun liftBase () Int {})",
            l.scale,mul(l.gain,"1"),1u64<<l.bits).unwrap();
        out.push_str(include_str!("index.smt2"));
    }
    if c.proof.cap {
        out.push_str(include_str!("bounds.smt2"))
    }
    out
}
