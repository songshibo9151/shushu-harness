use super::runtime::{Domain, Field, Output, Spec, Ty};
use super::{Binding, Expr, Metric, Node, Op, Program, Role};
use crate::stream::{Key, MAX_KEYS, Series, Write};
#[path = "lexer.rs"]
mod lexer;
use lexer::Token;
type R<T> = Result<T, String>;

const RESERVED: &[&str] = &[
    "一体", "发心", "输入", "守", "否则", "知", "行", "据", "验", "例", "止", "布尔", "整数", "真",
    "假", "若", "最大", "最小", "查行", "行数",
];

struct Line {
    tok: Vec<(usize, Token)>,
    custom: Option<String>,
    pos: usize,
    end: usize,
}
impl Line {
    fn peek(&self) -> Option<&Token> {
        self.tok.get(self.pos).map(|t| &t.1)
    }
    fn col(&self) -> usize {
        self.tok.get(self.pos).map_or(self.end, |t| t.0)
    }
    fn next(&mut self) -> R<Token> {
        let item = self.peek().cloned().ok_or("语句不完整")?;
        self.pos += 1;
        Ok(item)
    }
    fn eat(&mut self, s: &str) -> bool {
        if matches!(self.peek(),Some(Token::Sym(x)) if *x==s) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn expect(&mut self, s: &str) -> R<()> {
        if self.eat(s) {
            Ok(())
        } else {
            Err(format!("缺少 {s}"))
        }
    }
    fn ident(&mut self) -> R<String> {
        if let Token::Id(x) = self.next()? {
            Ok(x)
        } else {
            Err("需要名称".into())
        }
    }
    fn name(&mut self) -> R<String> {
        let x = self.ident()?;
        if RESERVED.contains(&x.as_str()) {
            return Err(format!("「{x}」是保留字"));
        }
        if x.len() > 192 {
            return Err("名称过长".into());
        }
        Ok(x)
    }
    fn message(&mut self) -> R<String> {
        match self.next()? {
            Token::Text(t) if !t.trim().is_empty() && !t.chars().any(char::is_control) => Ok(t),
            _ => Err("需要不含控制字符的非空引号文字".into()),
        }
    }
    fn otherwise(&mut self) -> R<String> {
        if self.ident()? != "否则" {
            return Err("需要「否则」和原因文字".into());
        }
        self.message()
    }
    fn num(&mut self) -> R<i64> {
        let negative = self.eat("-");
        if let Token::Number(n) = self.next()? {
            let v = i128::from(n);
            return i64::try_from(if negative { -v } else { v })
                .map_err(|_| "超出 64 位整数范围".into());
        }
        Err("需要整数".into())
    }
    fn domain(&mut self, s: &mut Spec) -> R<Domain> {
        if let Some(Token::Id(name)) = self.peek() {
            let d = match name.as_str() {
                "布尔" => Domain::Bool,
                "整数" => Domain::Num(i64::MIN, i64::MAX),
                _ => return Err("输入类型应为 布尔、整数、整数区间或文本列表".into()),
            };
            self.pos += 1;
            return Ok(d);
        }
        if self.eat("[") {
            let mut ids = Vec::new();
            loop {
                let x = self.message()?;
                let id = intern(s, x)?;
                if ids.contains(&id) {
                    return Err("文本选项重复".into());
                }
                ids.push(id);
                if self.eat("]") {
                    break;
                }
                self.expect(",")?;
            }
            return Ok(Domain::Text(ids));
        }
        let lo = self.num()?;
        self.expect("..")?;
        let hi = self.num()?;
        if lo > hi {
            return Err("区间下限不能大于上限".into());
        }
        Ok(Domain::Num(lo, hi))
    }

    fn field(&mut self, p: &Program, ty: Ty) -> R<usize> {
        let name = self.ident()?;
        p.spec
            .fields
            .iter()
            .position(|f| f.name == name && f.domain.ty() == ty)
            .ok_or_else(|| format!("「{name}」必须是已声明的 {ty:?} 输入"))
    }
    fn fold(&mut self, p: &mut Program, kind: &str) -> R<Expr> {
        let name = &p.spec.series.as_ref().ok_or("聚合需要先声明集合")?.name;
        let expect_set = |l: &mut Self| -> R<()> {
            if l.ident()? != *name {
                return Err(format!("这里应引用集合「{name}」"));
            }
            Ok(())
        };
        let (metric, has_key, nested) = match kind {
            "项数" => {
                expect_set(self)?;
                (Metric::Size, false, false)
            }
            "计数" => {
                expect_set(self)?;
                if self.eat(">=") {
                    (Metric::Reached, true, false)
                } else if self.eat("<") {
                    (Metric::Below, true, false)
                } else {
                    return Err("计数支持 集合 >= 阈值 或 集合 < 阈值".into());
                }
            }
            "求和" => {
                let fun = self.ident()?;
                if &fun == name {
                    (Metric::Total, false, false)
                } else if self
                    .custom
                    .as_ref()
                    .map_or(fun == "最小" || fun == "超出", |name| name == &fun)
                {
                    self.expect("(")?;
                    expect_set(self)?;
                    self.expect(",")?;
                    (
                        if fun == "最小" || self.custom.is_some() {
                            Metric::Capped
                        } else {
                            Metric::Excess
                        },
                        true,
                        true,
                    )
                } else {
                    return Err(if let Some(f) = &self.custom {
                        format!("逐项程序须写 求和({f}(集合,参数))")
                    } else {
                        "求和支持集合、最小(集合,阈值) 或 超出(集合,阈值)".into()
                    });
                }
            }
            _ => unreachable!(),
        };
        let mut slot = 0;
        if has_key {
            let key = if matches!(self.peek(), Some(Token::Id(_))) {
                let i = self.field(p, Ty::Num)?;
                let Domain::Num(a, b) = p.spec.fields[i].domain else {
                    unreachable!()
                };
                let sign = if self.eat("+") {
                    1
                } else if self.eat("-") {
                    -1
                } else {
                    0
                };
                let offset = if sign == 0 {
                    0
                } else {
                    let Token::Number(n) = self.next()? else {
                        return Err("阈值偏移只支持非负整数常量".into());
                    };
                    sign * i32::from(u16::try_from(n).map_err(|_| "阈值偏移过大")?)
                };
                if a < 0 || b > 65535 || a + i64::from(offset) < 0 || b + i64::from(offset) > 65535
                {
                    return Err("阈值输入范围须包含在 0..65535 内".into());
                }
                if offset == 0 {
                    Key::Field(i)
                } else {
                    Key::Shift(i, offset)
                }
            } else {
                Key::Fixed(u16::try_from(self.num()?).map_err(|_| "阈值常量超出 0..65535")?)
            };
            let s = p.spec.series.as_mut().unwrap();
            if let Some(i) = s.keys.iter().position(|&k| k == key) {
                slot = i
            } else {
                if s.keys.len() >= MAX_KEYS {
                    return Err("同一程序最多 8 个不同阈值".into());
                }
                slot = s.keys.len();
                s.keys.push(key)
            }
        }
        if nested {
            self.expect(")")?
        }
        self.expect(")")?;
        Ok(Expr {
            ty: Ty::Num,
            kind: Node::Measure(metric, slot),
        })
    }
    fn expr(&mut self, p: &mut Program, min_bp: u8, depth: usize) -> R<Expr> {
        if depth > 60 {
            return Err("嵌套太深，请拆分为多个知".into());
        }
        let mut left = match self.peek().cloned().ok_or("缺少表达式")? {
            Token::Number(_) => Expr::lit(Ty::Num, self.num()?),
            Token::Text(t) => {
                self.pos += 1;
                Expr::lit(Ty::Text, intern(&mut p.spec, t)?)
            }
            Token::Id(word) => {
                self.pos += 1;
                match word.as_str() {
                    "真" => Expr::lit(Ty::Bool, 1),
                    "假" => Expr::lit(Ty::Bool, 0),
                    "项数" | "计数" | "求和" if self.eat("(") => self.fold(p, &word)?,
                    _ if self.eat("(") => {
                        let op = match word.as_str() {
                            "若" => Op::If,
                            "最小" => Op::Min,
                            "最大" => Op::Max,
                            "查行" => Op::Query,
                            "行数" => Op::Count,
                            _ => return Err(format!("未知函数「{word}」")),
                        };
                        let mut args = Vec::new();
                        if !self.eat(")") {
                            loop {
                                args.push(self.expr(p, 0, depth + 1)?);
                                if self.eat(")") {
                                    break;
                                }
                                self.expect(",")?;
                            }
                        }
                        apply(op, args)?
                    }
                    _ => {
                        let (id, ty) = lookup(p, &word)
                            .ok_or_else(|| format!("未定义「{word}」，须先定义后使用"))?;
                        Expr {
                            ty,
                            kind: Node::Ref(id),
                        }
                    }
                }
            }
            Token::Sym("(") => {
                self.pos += 1;
                let ex = self.expr(p, 0, depth + 1)?;
                self.expect(")")?;
                ex
            }
            Token::Sym("-")
                if matches!(self.tok.get(self.pos + 1), Some((_, Token::Number(_)))) =>
            {
                Expr::lit(Ty::Num, self.num()?)
            }
            Token::Sym(sym @ ("!" | "-")) => {
                self.pos += 1;
                let inner = self.expr(p, 15, depth + 1)?;
                apply(if sym == "!" { Op::Not } else { Op::Neg }, vec![inner])?
            }
            _ => return Err("需要表达式、名字或常量".into()),
        };
        while let Some(Token::Sym(sym)) = self.peek() {
            let (bp, op) = match *sym {
                "||" => (1, Op::Or),
                "&&" => (3, Op::And),
                "==" => (5, Op::Eq),
                "!=" => (5, Op::Ne),
                "<" => (7, Op::Lt),
                "<=" => (7, Op::Le),
                ">" => (7, Op::Gt),
                ">=" => (7, Op::Ge),
                "+" => (9, Op::Add),
                "-" => (9, Op::Sub),
                "*" => (11, Op::Mul),
                "/" => (11, Op::Div),
                "%" => (11, Op::Rem),
                _ => break,
            };
            if bp < min_bp {
                break;
            }
            self.pos += 1;
            let right = self.expr(p, bp + 1, depth + 1)?;
            left = apply(op, vec![left, right])?;
        }
        Ok(left)
    }
}
fn intern(s: &mut Spec, x: String) -> R<i64> {
    if let Some(i) = s.texts.iter().position(|a| *a == x) {
        return Ok(i as i64);
    }
    if s.texts.len() >= 1024 {
        return Err("文本常量过多".into());
    }
    s.texts.push(x);
    Ok((s.texts.len() - 1) as i64)
}

fn lookup(p: &Program, name: &str) -> Option<(usize, Ty)> {
    p.spec
        .fields
        .iter()
        .enumerate()
        .find(|(_, f)| f.name == name)
        .map(|(i, f)| (i, f.domain.ty()))
        .or_else(|| {
            p.bindings
                .iter()
                .enumerate()
                .find(|(_, b)| b.name == name)
                .map(|(i, b)| (i + p.spec.fields.len(), b.expr.ty))
        })
}
impl Expr {
    fn lit(ty: Ty, v: i64) -> Self {
        Self {
            ty,
            kind: Node::Lit(v),
        }
    }
    fn contains_query(&self) -> bool {
        match &self.kind {
            Node::Apply(op, args) => *op == Op::Query || args.iter().any(Self::contains_query),
            _ => false,
        }
    }
    pub(crate) fn has_measure(&self) -> bool {
        match &self.kind {
            Node::Measure(..) => true,
            Node::Apply(_, a) => a.iter().any(Self::has_measure),
            _ => false,
        }
    }
}
fn apply(op: Op, args: Vec<Expr>) -> R<Expr> {
    use Ty::*;
    let types = args.iter().map(|e| e.ty).collect::<Vec<_>>();
    let ty = match (op, types.as_slice()) {
        (Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem | Op::Min | Op::Max, [Num, Num]) => Num,
        (Op::Neg, [Num]) => Num,
        (Op::Not, [Bool]) | (Op::Or | Op::And, [Bool, Bool]) => Bool,
        (Op::Lt | Op::Le | Op::Gt | Op::Ge, [Num, Num]) => Bool,
        (Op::Eq | Op::Ne, [a, b]) if a == b && *a != Lines => Bool,
        (Op::If, [Bool, a, b]) if a == b && *a != Lines => *a,
        (Op::Query, [Num, Text]) => Lines,
        (Op::Count, [Lines]) => Num,
        _ => return Err(format!("类型或参数数量不匹配，{op:?} 收到 {types:?}")),
    };
    Ok(Expr {
        ty,
        kind: Node::Apply(op, args),
    })
}

fn revision(src: &str) -> String {
    // Human-readable change detector, no security or authorization role.
    let mut code = 0xcbf29ce484222325u64;
    for b in src.bytes() {
        code = (code ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
    format!("u03-{code:016x}")
}
pub fn parse(src: &str) -> R<Program> {
    read(src, false).map(|(p, _)| p)
}

// The fourth edition keeps the classic parser and optimizer separate from
// user-defined folds. A custom fold never enters the classic min optimizer.
pub(crate) fn read(src: &str, allow_custom: bool) -> R<(Program, Option<Expr>)> {
    if src.len() > 512 * 1024 {
        return Err("源码超过 512 KiB".into());
    }
    let mut program = Program {
        window: None,
        spec: Spec {
            revision: revision(src),
            ..Spec::default()
        },
        guards: Vec::new(),
        bindings: Vec::new(),
        checks: Vec::new(),
        tasks: Vec::new(),
    };
    let mut phase = 0;
    let mut custom = None;
    let mut term = None;
    let mut count = 0;
    for (i, line) in src.trim_start_matches('\u{feff}').lines().enumerate() {
        let n = i + 1;
        let tokens = lexer::lex(line).map_err(|e| format!("第 {n} 行，{e}"))?;
        if tokens.is_empty() {
            continue;
        }
        count += 1;
        if count > 1024 {
            return Err("指令超过 1024 行".into());
        }
        let mut l = Line {
            tok: tokens,
            custom: custom.clone(),
            pos: 0,
            end: line.chars().count() + 1,
        };
        if allow_custom && matches!(l.peek(),Some(Token::Id(k)) if k=="复用") {
            if phase != 3
                || program.window.is_some()
                || term.is_some()
                || !program.spec.fields.is_empty()
            {
                return Err(format!("第 {n} 行，复用只写一次，放在集合之后、输入之前"));
            }
            let series = program.spec.series.as_ref().ok_or("复用需要先声明集合")?;
            l.next()?;
            if l.ident()? != series.name || l.ident()? != "回看" {
                return Err(format!("第 {n} 行，应写 复用 {} 回看 8 列", series.name));
            }
            let cap = l.num()?;
            if !(2..=16).contains(&cap) || l.ident()? != "列" || l.peek().is_some() {
                return Err(format!("第 {n} 行，回看列数须在 2 到 16 之间"));
            }
            program.window = Some(cap as usize);
            continue;
        }
        if allow_custom && matches!(l.peek(),Some(Token::Id(k)) if k=="逐项") {
            if phase != 3 || program.spec.series.is_none() || term.is_some() {
                return Err(format!(
                    "第 {n} 行，逐项仅定义一次，放在集合之后、守和变更之前"
                ));
            }
            let (name, body) = l.definition().map_err(|e| format!("第 {n} 行，{e}"))?;
            if program.spec.series.as_ref().is_some_and(|s| s.name == name) {
                return Err("逐项函数不可与集合同名".into());
            }
            custom = Some(name);
            term = Some(body);
            continue;
        }
        statement(&mut l, n, &mut program, &mut phase)
            .and_then(|()| {
                if l.peek().is_some() {
                    Err("语句末尾有多余内容".into())
                } else {
                    Ok(())
                }
            })
            .map_err(|e| format!("第 {n} 行，第 {} 列附近，{e}", l.col()))?;
    }
    if phase != 8 {
        return Err("U 程序应以一体、发心开始，以止结束".into());
    }
    if let Some(name) = custom {
        if lookup(&program, &name).is_some() {
            return Err(format!("逐项函数「{name}」与变量重名"));
        }
        program.spec.revision = revision(src).replacen("u03-", "u04-", 1);
    }
    if program.window.is_some() {
        program.spec.revision = revision(src).replacen("u03-", "u05-", 1);
    }
    Ok((program, term))
}

impl Line {
    fn definition(&mut self) -> R<(String, Expr)> {
        self.next()?;
        let name = self.name()?;
        if ["逐项", "求和", "计数", "项数", "超出", "变更"].contains(&name.as_str()) {
            return Err("不能用内置操作命名逐项函数".into());
        }
        self.expect("(")?;
        let a = self.name()?;
        self.expect(",")?;
        let b = self.name()?;
        if a == b {
            return Err("两个形参应不同".into());
        }
        self.expect(")")?;
        self.expect("=")?;
        // The body has exactly two integer slots. No documents or event
        // bindings, hence it can be checked independently on the finite grid.
        let mut p = Program {
            window: None,
            spec: Spec {
                fields: [a, b]
                    .into_iter()
                    .map(|name| Field {
                        name,
                        domain: Domain::Num(0, 65535),
                    })
                    .collect(),
                ..Spec::default()
            },
            guards: vec![],
            bindings: vec![],
            checks: vec![],
            tasks: vec![],
        };
        let expr = self.expr(&mut p, 0, 0)?;
        if self.peek().is_some()
            || expr.ty != Ty::Num
            || expr.contains_query()
            || !p.spec.texts.is_empty()
        {
            return Err("逐项需要只使用整数和布尔运算、返回整数的完整表达式".into());
        }
        Ok((name, expr))
    }
}

fn finish_task(p: &Program) -> R<()> {
    if let Some(t) = p.tasks.last() {
        if !p.bindings[t.start..].iter().any(|b| b.role == Role::Act) {
            return Err(format!("任务「{}」缺少行结果", t.name));
        }
        if t.check == p.checks.len() {
            return Err(format!("任务「{}」缺少独立验收", t.name));
        }
    }
    Ok(())
}

fn statement(l: &mut Line, n: usize, p: &mut Program, phase: &mut u8) -> R<()> {
    let k = l.ident()?;
    if k == "任务" {
        if !(2..=6).contains(phase) || p.spec.series.is_none() {
            return Err("任务放在集合、输入、守和变更之后，例之前".into());
        }
        if p.tasks.is_empty() && (!p.bindings.is_empty() || !p.checks.is_empty()) {
            return Err("第一个任务必须放在所有知、行、据和验之前".into());
        }
        finish_task(p)?;
        let name = l.name()?;
        if p.tasks.iter().any(|t| t.name == name) {
            return Err(format!("重复任务「{name}」"));
        }
        p.tasks.push(super::Task {
            name,
            start: p.bindings.len(),
            check: p.checks.len(),
        });
        *phase = 5;
        return Ok(());
    }
    let next = match k.as_str() {
        "一体" => 1,
        "发心" => 2,
        "集合" | "初值" | "输入" => 3,
        "守" | "变更" => 4,
        "知" | "行" | "据" => 5,
        "验" => 6,
        "例" => 7,
        "止" => 8,
        _ => return Err(format!("未知语句「{k}」")),
    };
    if *phase == 8
        || next < *phase
        || (next < 3 && next != *phase + 1)
        || (*phase < 2 && next != *phase + 1)
    {
        return Err("顺序应为 一体、发心、集合与初值、输入、守、变更、知/行/据、验、例、止".into());
    }
    *phase = next;
    match k.as_str() {
        "一体" => p.spec.name = l.name()?,
        "发心" => p.spec.intent = l.message()?,
        "集合" => {
            if p.spec.series.is_some() || !p.spec.fields.is_empty() {
                return Err("只可在输入前声明一个集合".into());
            }
            let name = l.name()?;
            if [
                "集合", "初值", "求和", "变更", "计数", "项数", "超出", "当", "最小",
            ]
            .contains(&name.as_str())
            {
                return Err("集合名与关键字冲突".into());
            }
            l.expect(":")?;
            let Domain::Num(0, hi) = l.domain(&mut p.spec)? else {
                return Err("集合值域从 0 开始".into());
            };
            let max = u16::try_from(hi).map_err(|_| "集合上界不可超过 65535")?;
            p.spec.series = Some(Series {
                name,
                max,
                initial: vec![],
                write: None,
                keys: vec![],
            });
        }
        "初值" => {
            let s = p.spec.series.as_mut().ok_or("需要先声明集合")?;
            if !p.spec.fields.is_empty() {
                return Err("初值必须在输入之前".into());
            }
            loop {
                let v = l.num()?;
                if !(0..=i64::from(s.max)).contains(&v) {
                    return Err("初值超出集合范围".into());
                }
                s.initial.push(v as u16);
                if !l.eat(",") {
                    break;
                }
            }
        }
        "变更" => {
            let s = p.spec.series.as_ref().ok_or("需要先声明集合")?;
            if s.write.is_some() {
                return Err("每条事件只允许一处变更".into());
            }
            if l.ident()? != s.name {
                return Err("变更的集合名不符".into());
            }
            l.expect("[")?;
            let at = l.field(p, Ty::Num)?;
            l.expect("]")?;
            l.expect("=")?;
            let value = l.field(p, Ty::Num)?;
            if l.ident()? != "当" {
                return Err("变更需要 当 布尔输入".into());
            }
            let when = l.field(p, Ty::Bool)?;
            if !matches!(p.spec.fields[value].domain,Domain::Num(a,b) if a>=0 && b<=i64::from(s.max))
            {
                return Err("变更值的输入范围必须包含在集合值域内".into());
            }
            p.spec.series.as_mut().unwrap().write = Some(Write { at, value, when });
        }
        "输入" => {
            if p.spec.fields.len() >= 64 {
                return Err("最多 64 项输入".into());
            }
            let name = l.name()?;
            l.expect(":")?;
            if lookup(p, &name).is_some() || p.spec.series.as_ref().is_some_and(|s| s.name == name)
            {
                return Err(format!("重复定义「{name}」"));
            }
            let domain = l.domain(&mut p.spec)?;
            p.spec.fields.push(Field { name, domain });
        }
        "守" | "验" => {
            let e = l.expr(p, 0, 0)?;
            if k == "守"
                && (e.has_measure() || p.spec.series.as_ref().is_some_and(|s| s.write.is_some()))
            {
                return Err("守必须先于变更且不能读取集合".into());
            }
            if e.ty != Ty::Bool {
                return Err(format!("「{k}」需要布尔条件"));
            }
            if e.contains_query() {
                return Err("查行只能直接赋给「行」".into());
            }
            let reason = l.otherwise()?;
            if k == "守" {
                p.guards.push((e, n));
                p.spec.vetoes.push(reason);
            } else {
                p.checks.push((e, n));
                p.spec.tests.push(reason);
            }
        }
        "知" | "行" | "据" => {
            let name = l.name()?;
            l.expect("=")?;
            if lookup(p, &name).is_some() || p.spec.series.as_ref().is_some_and(|s| s.name == name)
            {
                return Err(format!("重复定义「{name}」"));
            }
            let expr = l.expr(p, 0, 0)?;
            let role = match k.as_str() {
                "知" => Role::Know,
                "行" => Role::Act,
                _ => Role::Evidence,
            };
            if expr.contains_query() {
                if role != Role::Act
                    || !matches!(&expr.kind,Node::Apply(Op::Query,a) if !a.iter().any(Expr::contains_query))
                {
                    return Err("查行只能直接赋给「行」".into());
                }
                p.spec.documents = true;
            }
            if role != Role::Know {
                p.spec.outputs.push(Output {
                    name: name.clone(),
                    ty: expr.ty,
                    evidence: role == Role::Evidence,
                });
            }
            p.bindings.push(Binding {
                role,
                name,
                expr,
                line: n,
            });
        }
        "例" => {
            if p.spec.fields.is_empty() {
                return Err("零输入程序自动运行一次，无需「例」".into());
            }
            let mut row = Vec::new();
            for (i, f) in p.spec.fields.iter().enumerate() {
                if i != 0 {
                    l.expect(",")?;
                }
                let v = match f.domain.ty() {
                    Ty::Num => l.num()?,
                    Ty::Bool => match l.ident()?.as_str() {
                        "真" => 1,
                        "假" => 0,
                        _ => return Err("布尔例值使用真或假".into()),
                    },
                    Ty::Text => {
                        let t = l.message()?;
                        p.spec
                            .texts
                            .iter()
                            .position(|x| *x == t)
                            .ok_or("例值不在文本选项内")? as i64
                    }
                    Ty::Lines => unreachable!(),
                };
                if !f.domain.accepts(v) {
                    return Err(format!("「{}」例值越界", f.name));
                }
                row.push(v);
            }
            p.spec.examples.push(row);
        }
        "止" => {
            finish_task(p)?;
            if let Some(s) = p.spec.series.as_mut() {
                if !p.bindings.iter().any(|b| b.expr.has_measure())
                    && !p.checks.iter().any(|(e, _)| e.has_measure())
                {
                    return Err("已声明集合，请使用求和、计数或项数".into());
                }
                if s.keys.is_empty() {
                    s.keys.push(Key::Fixed(0));
                }
            }
            if !p.bindings.iter().any(|b| b.role == Role::Act) {
                return Err("至少需要一个行结果".into());
            }
            if p.checks.is_empty() {
                return Err("至少需要一次验收（验 条件 否则 原因）".into());
            }
        }
        _ => unreachable!(),
    }
    Ok(())
}
