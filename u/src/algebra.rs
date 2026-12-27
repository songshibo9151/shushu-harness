//! Exact, bounded affine arithmetic over shared aggregates. Unknowns abandon
//! the rewrite. Neither inputs nor test examples participate in the proof.
use super::{
    Expr, Metric, Node, Op, Program, Role,
    runtime::{Domain, Ty},
    stream::{Key, MAX_ITEMS},
};
use std::collections::BTreeMap;
use std::fmt::Write;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Atom {
    N,
    Sum,
    Cap(usize),
    Ge(usize),
    Input(usize),
}
use Atom::*;

// Bound every original intermediate in i64. Even if two terms eventually
// cancel, an overflowing *original* expression must not be skipped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Linear {
    c: i64,
    parts: BTreeMap<Atom, i64>,
}
impl Linear {
    fn constant(c: i64) -> Self {
        Self {
            c,
            ..Self::default()
        }
    }
    fn variable(k: Atom) -> Self {
        Self {
            c: 0,
            parts: BTreeMap::from([(k, 1)]),
        }
    }
    fn add_term(&mut self, k: Atom, n: i64) -> Option<()> {
        let v = self.parts.entry(k).or_default();
        *v = v.checked_add(n)?;
        if *v == 0 {
            self.parts.remove(&k);
        }
        Some(())
    }
    fn scaled(mut self, n: i64) -> Option<Self> {
        if n == 0 {
            return Some(Self::default());
        }
        self.c = self.c.checked_mul(n)?;
        for v in self.parts.values_mut() {
            *v = v.checked_mul(n)?;
        }
        Some(self)
    }
    fn plus(mut self, b: Self) -> Option<Self> {
        self.c = self.c.checked_add(b.c)?;
        for (k, v) in b.parts {
            self.add_term(k, v)?;
        }
        Some(self)
    }
    fn single(&self) -> Option<Atom> {
        if self.c != 0 || self.parts.len() != 1 {
            return None;
        }
        let (&k, &v) = self.parts.first_key_value()?;
        (v == 1).then_some(k)
    }
    fn interval(&self, p: &Program) -> Option<(i64, i64)> {
        let s = p.spec.series.as_ref()?;
        let n = MAX_ITEMS as i64;
        let mut lo = i128::from(self.c);
        let mut hi = lo;
        for (&k, &w) in &self.parts {
            let (a, b) = match k {
                N => (1, n),
                Sum | Cap(_) => (0, n * i64::from(s.max)),
                Ge(_) => (0, n),
                Input(i) => match p.spec.fields[i].domain {
                    Domain::Num(a, b) => (a, b),
                    _ => return None,
                },
            };
            let (x, y) = (i128::from(a) * i128::from(w), i128::from(b) * i128::from(w));
            lo = lo.checked_add(x.min(y))?;
            hi = hi.checked_add(x.max(y))?;
        }
        Some((lo.try_into().ok()?, hi.try_into().ok()?))
    }
    // Compare exact coefficient vectors in the basis H(i,d) =
    // sum min(x,input_i+d). One rank is a discrete difference of H.
    // Constants form a distinct family. Negative offsets are symbolic,
    // never cast to u16. Equality here suffices even for a zero threshold.
    fn discover(&self, keys: &[Key]) -> Option<Self> {
        let threshold = |key: Key| match key {
            Key::Field(i) => (Some(i), 0),
            Key::Shift(i, d) => (Some(i), d),
            Key::Fixed(v) => (None, i32::from(v)),
        };
        let mut algebra = self.clone();
        let mut vector = BTreeMap::new();
        for (&a, &v) in &self.parts {
            if let Cap(j) | Ge(j) = a {
                let (f, d) = threshold(keys[j]);
                *vector.entry((f, d)).or_insert(0i128) += i128::from(v);
                if a == Ge(j) {
                    *vector.entry((f, d - 1)).or_insert(0i128) -= i128::from(v);
                }
                algebra.parts.remove(&a);
            }
        }
        vector.retain(|_, v| *v != 0);
        if vector.is_empty() {
            return Some(algebra);
        }
        if vector.len() <= 2 {
            for (j, &key) in keys.iter().enumerate() {
                let (f, d) = threshold(key);
                let Some(&w) = vector.get(&(f, d)) else {
                    continue;
                };
                let atom = if vector.len() == 1 {
                    Cap(j)
                } else if vector.get(&(f, d - 1)) == Some(&-w) {
                    Ge(j)
                } else {
                    continue;
                };
                algebra.add_term(atom, i64::try_from(w).ok()?)?;
                return Some(algebra);
            }
        }
        self.clone().adjacent(keys)
    }
    // Turn equal and opposite adjacent cap terms into an exact rank. For
    // integers x>=0, min(x,k)-min(x,k-1) equals the indicator x>=k.
    fn adjacent(mut self, keys: &[Key]) -> Option<Self> {
        let origin = |k: Key| match k {
            Key::Field(i) => (Some(i), 0),
            Key::Shift(i, d) => (Some(i), d),
            Key::Fixed(v) => (None, i32::from(v)),
        };
        for (a, &high) in keys.iter().enumerate() {
            let (field, v) = origin(high);
            let Some(b) = keys.iter().position(|&key| origin(key) == (field, v - 1)) else {
                continue;
            };
            let (Some(&x), Some(&y)) = (self.parts.get(&Cap(a)), self.parts.get(&Cap(b))) else {
                continue;
            };
            if x != y.checked_neg()? {
                continue;
            }
            self.parts.remove(&Cap(a));
            self.parts.remove(&Cap(b));
            self.add_term(Ge(a), x)?;
        }
        Some(self)
    }
}

type Forms = Vec<Option<Linear>>;
fn form(e: &Expr, p: &Program, regs: &Forms) -> Option<Linear> {
    if e.ty != Ty::Num {
        return None;
    }
    let s = p.spec.series.as_ref()?;
    let size = p.spec.fields.len();
    let f = |x: &Expr| form(x, p, regs);
    let r = match &e.kind {
        Node::Lit(n) => Linear::constant(*n),
        Node::Enough(..) => return None,
        Node::Ref(i) if *i < size => Linear::variable(Input(*i)),
        Node::Ref(i) => regs.get(*i - size)?.clone()?,
        Node::Measure(m, j) => {
            let key = s.keys[*j];
            let cap = match key {
                Key::Fixed(0) => Linear::constant(0),
                Key::Fixed(k) if k >= s.max => Linear::variable(Sum),
                _ => Linear::variable(Cap(*j)),
            };
            let ge = match key {
                Key::Fixed(0) => Linear::variable(N),
                Key::Fixed(k) if k > s.max => Linear::constant(0),
                _ => Linear::variable(Ge(*j)),
            };
            match m {
                Metric::Capped => cap,
                Metric::Excess => Linear::variable(Sum).plus(cap.scaled(-1)?)?,
                Metric::Reached => ge,
                Metric::Below => Linear::variable(N).plus(ge.scaled(-1)?)?,
                Metric::Total => Linear::variable(Sum),
                Metric::Size => Linear::variable(N),
            }
        }
        Node::Apply(op, args) => match op {
            Op::Add => f(&args[0])?.plus(f(&args[1])?)?,
            Op::Sub => f(&args[0])?.plus(f(&args[1])?.scaled(-1)?)?,
            Op::Neg => f(&args[0])?.scaled(-1)?,
            Op::Mul => {
                let a = f(&args[0])?;
                let b = f(&args[1])?;
                if a.parts.is_empty() {
                    b.scaled(a.c)?
                } else if b.parts.is_empty() {
                    a.scaled(b.c)?
                } else {
                    return None;
                }
            }
            _ => return None,
        },
    };
    r.interval(p)?;
    Some(r)
}
fn term(kind: Node) -> Expr {
    Expr { ty: Ty::Num, kind }
}
fn rebuild(v: &Linear, p: &Program) -> Option<Expr> {
    // Only synthesize short forms. Check the reconstructed operations as well
    // as the original so regrouping cannot create an intermediate overflow.
    if v.parts.len() > 4 {
        return None;
    }
    let mut out = None;
    for (&k, &w) in &v.parts {
        let a = term(match k {
            N => Node::Measure(Metric::Size, 0),
            Sum => Node::Measure(Metric::Total, 0),
            Cap(j) => Node::Measure(Metric::Capped, j),
            Ge(j) => Node::Measure(Metric::Reached, j),
            Input(i) => Node::Ref(i),
        });
        let x = if w == 1 {
            a
        } else {
            term(Node::Apply(Op::Mul, vec![term(Node::Lit(w)), a]))
        };
        out = Some(match out {
            None => x,
            Some(prev) => term(Node::Apply(Op::Add, vec![prev, x])),
        });
    }
    let out = match out {
        None => term(Node::Lit(v.c)),
        Some(x) if v.c == 0 => x,
        Some(x) => term(Node::Apply(Op::Add, vec![x, term(Node::Lit(v.c))])),
    };
    (form(&out, p, &vec![])?.eq(v)).then_some(out)
}

fn guaranteed(e: &Expr, p: &Program, regs: &Forms) -> bool {
    let Node::Apply(op, args) = &e.kind else {
        return e.ty == Ty::Bool && matches!(e.kind, Node::Lit(1));
    };
    if *op == Op::And {
        return args.iter().all(|item| guaranteed(item, p, regs));
    }
    if !matches!(op, Op::Le | Op::Ge | Op::Eq | Op::Lt | Op::Gt) {
        return false;
    }
    let (Some(mut x), Some(mut y)) = (form(&args[0], p, regs), form(&args[1], p, regs)) else {
        return false;
    };
    if matches!(op, Op::Ge | Op::Gt) {
        std::mem::swap(&mut x, &mut y);
    }
    if *op == Op::Eq {
        return x == y;
    }
    let (Some((_, hi)), Some((lo, _))) = (x.interval(p), y.interval(p)) else {
        return false;
    };
    if matches!(op, Op::Lt | Op::Gt) {
        return hi < lo;
    }
    hi <= lo
        || x == y
        || matches!(
            (x.single(), y.single()),
            (Some(Cap(_)), Some(Sum)) | (Some(Ge(_)), Some(N))
        )
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Limit {
    pub key: Key,
    pub field: usize,
    pub status: i32,
}
fn shortcut(p: &Program, regs: &Forms) -> Option<Limit> {
    // A possible trap or a document effect anywhere before the decision
    // forbids the shortcut. Statically true postconditions remain on the
    // full path as active safeguards, including the nonnegative checks.
    if regs.iter().any(Option::is_none) || p.spec.documents {
        return None;
    }
    for (i, (e, _)) in p.checks.iter().enumerate() {
        if guaranteed(e, p, regs) {
            continue;
        }
        let Node::Apply(op, items) = &e.kind else {
            return None;
        };
        let (l, r) = match op {
            Op::Le => (0, 1),
            Op::Ge => (1, 0),
            _ => return None,
        };
        let Cap(slot) = form(&items[l], p, regs)?.single()? else {
            return None;
        };
        let Input(field) = form(&items[r], p, regs)?.single()? else {
            return None;
        };
        return Some(Limit {
            key: p.spec.series.as_ref()?.keys[slot],
            field,
            status: i as i32 + 1,
        });
    }
    None
}

#[derive(Debug, Default)]
pub(crate) struct Proof {
    pub lowered: Option<Program>,
    pub omitted: Vec<bool>,
    pub limit: Option<Limit>,
    pub report: String,
}
fn walk(e: &Expr, f: &mut impl FnMut(&Node)) {
    f(&e.kind);
    if let Node::Apply(_, args) = &e.kind {
        for a in args {
            walk(a, f)
        }
    }
}
fn remap(e: &mut Expr, slots: &[usize]) {
    match &mut e.kind {
        Node::Measure(Metric::Total | Metric::Size, j) => *j = 0,
        Node::Measure(_, j) => *j = slots[*j],
        Node::Apply(_, args) => {
            for a in args {
                remap(a, slots)
            }
        }
        _ => (),
    }
}
fn cost(e: &Expr) -> (usize, usize) {
    let (mut groups, mut nodes) = (0, 0);
    walk(e, &mut |n| {
        nodes += 1;
        groups += usize::from(matches!(
            n,
            Node::Measure(
                Metric::Capped | Metric::Below | Metric::Reached | Metric::Excess,
                _
            )
        ));
    });
    (groups, nodes)
}

pub(crate) fn analyze(p: &Program) -> Proof {
    let Some(s) = p.spec.series.as_ref() else {
        return Proof::default();
    };
    let mut q = p.clone();
    let mut report = String::new();
    let mut regs = Vec::new();
    let inputs = p.spec.fields.len();
    let mut calls = 0;
    for t in &p.tasks {
        writeln!(
            report,
            "任务 {} · 共用同一候选集合，验收通过后统一提交",
            t.name
        )
        .unwrap();
    }
    for (i, b) in p.bindings.iter().enumerate() {
        let mut raw = 0;
        walk(&b.expr, &mut |n| {
            if matches!(n, Node::Measure(..)) {
                raw += 1
            }
        });
        calls += raw;
        let f = form(&b.expr, p, &regs);
        if let Some(original) = &f
            && let Some(small) = original.discover(&s.keys)
            && let Some(out) = rebuild(&small, p)
            && b.expr != out
            && (cost(&out) < cost(&b.expr)
                || (&small != original && cost(&out).0 <= 1)
                || (matches!(b.expr.kind, Node::Apply(..))
                    && matches!(out.kind, Node::Measure(..) | Node::Lit(_))))
        {
            let reason = if &small != original
                && original.parts.len() == 2
                && original.parts.keys().all(|k| matches!(k, Cap(_)))
            {
                "相邻限额之差等于达线项数"
            } else if &small != original {
                "多个阈值的差分系数相消，保留等价的较短公式"
            } else if matches!(out.kind, Node::Measure(Metric::Total, _)) {
                "互补项合并为集合总量"
            } else if matches!(out.kind, Node::Measure(Metric::Size, _)) {
                "互补项合并为集合项数"
            } else if let Node::Lit(_) = out.kind {
                "消去恒等项或越界阈值"
            } else {
                "合并线性同类项"
            };
            writeln!(
                report,
                "等价 · 第 {} 行 {} · {reason}，原式及新式中间值均在整数范围内",
                b.line, b.name
            )
            .unwrap();
            q.bindings[i].expr = out;
        }
        regs.push(f);
    }
    let limit = shortcut(p, &regs);
    // A Boolean client is allowed to stop on a witness. A client asking how
    // much is available must still get the complete amount.
    let mut decision = false;
    if calls == 1
        && !p.spec.documents
        && !p.checks.iter().any(|(e, _)| {
            let mut found = false;
            walk(e, &mut |n| found |= matches!(n, Node::Measure(..)));
            found
        })
    {
        for b in &mut q.bindings {
            if let Node::Apply(op, pair) = &b.expr.kind
                && matches!(op, Op::Ge | Op::Le)
            {
                let (a, z) = if *op == Op::Ge { (0, 1) } else { (1, 0) };
                if let Node::Measure(Metric::Capped, j) = pair[a].kind
                    && let Node::Ref(goal) = pair[z].kind
                    && goal < inputs
                {
                    b.expr.kind = Node::Enough(s.keys[j], goal);
                    writeln!(report,"判定 · {} 只需要知道能否满足{}，达到下界或超过理论上界即可答复，其余按完整公式执行。",b.name,p.spec.fields[goal].name).unwrap();
                    decision = true;
                }
            }
        }
    }
    if let Some(bound) = limit {
        writeln!(report,"短判 · 验 {} 的上限为 {}。此前的验已证明恒真，单项或前缀已超额即可拒绝，仍先检查守与变更下标。",bound.status,p.spec.fields[bound.field].name).unwrap();
    }
    let mut live = vec![false; p.bindings.len()];
    let mut omitted = vec![false; p.bindings.len()];
    let mut needed = vec![false; s.keys.len()];
    let mut total = false;
    let mark = |e: &Expr, live: &mut [bool], needed: &mut [bool], total: &mut bool| {
        walk(e, &mut |n| match n {
            Node::Ref(i) if *i >= inputs => live[*i - inputs] = true,
            Node::Measure(Metric::Total, _) => *total = true,
            Node::Measure(Metric::Size, _) => (),
            Node::Measure(_, j) => needed[*j] = true,
            _ => (),
        });
    };
    for (expr, _) in &q.checks {
        mark(expr, &mut live, &mut needed, &mut total)
    }
    for (i, b) in q.bindings.iter_mut().enumerate().rev() {
        if b.role != Role::Know || live[i] || regs[i].is_none() {
            mark(&b.expr, &mut live, &mut needed, &mut total)
        } else {
            omitted[i] = true;
            b.expr = term(Node::Lit(0));
        }
    }
    let mut slots = vec![0; s.keys.len()];
    let mut keys = vec![];
    for (i, &needed) in needed.iter().enumerate() {
        if needed {
            slots[i] = keys.len();
            keys.push(s.keys[i])
        }
    }
    if keys.is_empty() && total {
        keys.push(Key::Fixed(0));
    }
    for b in &mut q.bindings {
        remap(&mut b.expr, &slots)
    }
    for (expr, _) in &mut q.checks {
        remap(expr, &slots)
    }
    let text = if decision {
        "判断一次，按需回到完整计算".to_owned()
    } else if keys.is_empty() {
        "只需项数，不访问元素".to_owned()
    } else if !needed.contains(&true) {
        "只需总量，无需分阈值".to_owned()
    } else {
        format!("{} 组阈值", keys.len())
    };
    writeln!(
        report,
        "合算 · 知行据原有 {calls} 处聚合，{} 个阈值位置 → {text}。所有任务共享，保留独立验收。",
        s.keys.len()
    )
    .unwrap();
    q.spec.series.as_mut().unwrap().keys = keys;
    Proof {
        lowered: Some(q),
        limit,
        report,
        omitted,
    }
}
