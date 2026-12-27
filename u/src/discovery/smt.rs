//! Portable counterexample queries. This encoding is separate from Rust code
//! emission. Any external solver is optional, never a runtime dependency.
use super::{Checked, Expr, Node, Op, shape::Shape};
use std::fmt::Write as _;

fn int(n: i64) -> String {
    if n < 0 {
        format!("(- {})", n.unsigned_abs())
    } else {
        n.to_string()
    }
}
fn expr(e: &Expr) -> String {
    match &e.kind {
        Node::Lit(v) if e.ty == crate::runtime::Ty::Bool => (*v != 0).to_string(),
        Node::Lit(v) => int(*v),
        Node::Ref(i) => ["x", "k"][*i].to_owned(),
        Node::Apply(op, args) => {
            let args = args.iter().map(expr).collect::<Vec<_>>().join(" ");
            use Op::*;
            let fun = match op {
                Add => "+",
                Sub | Neg => "-",
                Mul => "*",
                Div => "sdiv",
                Rem => "srem",
                Not => "not",
                And => "and",
                Or => "or",
                Eq => "=",
                Ne => "distinct",
                Lt => "<",
                Le => "<=",
                Gt => ">",
                Ge => ">=",
                If => "ite",
                Min => "smaller",
                Max => "larger",
                Query | Count => unreachable!("no documents in a term"),
            };
            format!("({fun} {args})")
        }
        _ => unreachable!("no aggregate in a term"),
    }
}

// Interpolate runs of exact second differences, balanced by intervals to
// avoid deeply nested SMT terms. A singleton is always represented exactly.
fn axis(t: &[i64], arg: &str) -> String {
    fn tree(runs: &[(usize, String)], arg: &str) -> String {
        if runs.len() == 1 {
            return runs[0].1.clone();
        }
        let j = runs.len() / 2;
        format!(
            "(ite (< {arg} {}) {} {})",
            runs[j].0,
            tree(&runs[..j], arg),
            tree(&runs[j..], arg)
        )
    }
    let mut runs = vec![];
    let mut start = 0;
    let period = match Shape::infer(t) {
        Shape::Table(v) if v.len() < t.len() => v.len(),
        _ => t.len(),
    };
    while start < period {
        let a = t[start];
        let b = t.get(start + 1).copied().unwrap_or(a) - a;
        let c = t.get(start + 2).copied().unwrap_or(a + 2 * b) - a - 2 * b;
        let mut end = (start + 3).min(period);
        while end < period && t[end] - 2 * t[end - 1] + t[end - 2] == c {
            end += 1
        }
        let mut val = int(a);
        if b != 0 {
            val = format!("(+ {val} (* {} z))", int(b))
        }
        if c != 0 {
            let quad = if c % 2 == 0 {
                format!("(* {} z (- z 1))", int(c / 2))
            } else {
                format!("(div (* {} z (- z 1)) 2)", int(c))
            };
            val = format!("(+ {val} {quad})")
        }
        runs.push((start, format!("(let ((z (- q {start}))) {val})")));
        start = end;
    }
    let arg = if period < t.len() {
        format!("(mod {arg} {period})")
    } else {
        arg.to_string()
    };
    format!("(let ((q {arg})) {})", tree(&runs, "q"))
}

pub(super) fn export(proof: &Checked<'_>) -> String {
    let p = proof.problem;
    let c = &proof.data;
    let mut out = String::from(include_str!("laws.smt2"));
    out.push_str(
        r#"
;; Query on the actual finite U term. Overflow and definedness are checked
;; separately by the complete checked-i64 evaluation in certify.
(echo "scalar")
(push)
(declare-const k Int)
(define-fun smaller ((v Int) (w Int)) Int (ite (<= v w) v w))
(define-fun larger ((v Int) (w Int)) Int (ite (>= v w) v w))
(define-fun magnitude ((v Int)) Int (ite (< v 0) (- v) v))
(define-fun sdiv ((v Int) (w Int)) Int
 (let ((q (div (magnitude v) (magnitude w)))) (ite (= (< v 0) (< w 0)) q (- q))))
(define-fun srem ((v Int) (w Int)) Int (- v (* (sdiv v w) w)))
"#,
    );
    writeln!(
        out,
        "(assert (and (<= 0 x) (< x {}) (<= 0 k) (< k {})))",
        p.nx, p.nk
    )
    .unwrap();
    let term = p
        .term
        .as_ref()
        .map_or_else(|| "(smaller x k)".to_owned(), expr);
    writeln!(out, "(define-fun target () Int (* {} {term}))", c.scale).unwrap();
    writeln!(out, "(define-fun value ((x Int) (k Int)) Int {term})").unwrap();
    let mut dot = String::from("0");
    for t in &c.terms {
        let (b, a) = (axis(&t.b, "x"), axis(&t.a, "k"));
        dot = format!("(+ {dot} (* {b} {a}))");
    }
    writeln!(out, "(define-fun guessed () Int {dot})").unwrap();
    for (j, range) in [&c.residual, &c.unseen].into_iter().enumerate() {
        for i in 0..2 {
            let tab = range.iter().map(|e| e[i]).collect::<Vec<_>>();
            writeln!(out, "(define-fun bracket{j}{i} () Int {})", axis(&tab, "k")).unwrap();
        }
    }
    out.push_str("(assert (not (and (covers bracket00 (- target guessed) bracket01) (covers bracket10 target bracket11)");
    if let Some(t) = &proof.dual {
        writeln!(
            out,
            " (<= target (* {} {}))",
            axis(t, "k"),
            axis(&c.terms[0].b, "x")
        )
        .unwrap();
    }
    if let Some(t) = &proof.ceiling {
        writeln!(out, " (<= {term} {})", axis(t, "x")).unwrap()
    }
    if proof.support {
        out.push_str(" (<= (value x k) x) (ite (= x 0) (= (value x k) 0) (and (<= (value (- x 1) k) (value x k)) (>= (* x (value (- x 1) k)) (* (- x 1) (value x k)))))");
    }
    if proof.nonnegative_tail {
        out.push_str(" (>= bracket00 0) (>= bracket10 0)");
    }
    if proof.curve {
        writeln!(out," (= (value x 0) 0) (= (value x {}) x) (=> (> k 0) (>= (value x k) (value x (- k 1)))) (=> (> k 1) (<= (+ (value x k) (value x (- k 2))) (* 2 (value x (- k 1)))))",p.nk-1).unwrap();
    }
    out.push_str(")))\n(check-sat)\n(pop)\n(exit)\n");
    out
}
