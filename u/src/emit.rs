//! Emit only closed Rust operators, compiler-owned names and escaped literals.
use super::{
    Engine, Expr, Metric, Node, Op, Role,
    plan::{Plan, Table},
    runtime::{Domain, Spec},
};
use std::fmt::Write as _;

pub(crate) fn expr(e: &Expr, spec: &Spec) -> String {
    let inputs = spec.fields.len();
    match &e.kind {
        Node::Lit(n) => format!("({n}i64)"),
        Node::Enough(k, i) => format!("i64::from(pool.covers({},x[{i}]))", key_code(k)),
        Node::Measure(m, j) => match m {
            Metric::Total => format!("q{j}.total"),
            Metric::Size => format!("q{j}.len"),
            Metric::Capped => format!("q{j}.capped"),
            Metric::Reached => format!("q{j}.reached"),
            Metric::Below => format!("(q{j}.len-q{j}.reached)"),
            Metric::Excess => format!("(q{j}.total-q{j}.capped)"),
        },
        Node::Ref(i) if *i < inputs => {
            // The TSV/embedded-example decoder enforces each domain once.
            // Expose those bounds to the optimizer without changing i64 semantics.
            let domain = &spec.fields[*i].domain;
            let narrow = match domain {
                Domain::Num(lo, hi) => storage(&[*lo, *hi]),
                Domain::Bool => "u8",
                Domain::Text(choices) => storage(choices),
            };
            if narrow == "i64" {
                format!("x[{i}]")
            } else {
                format!("i64::from(x[{i}] as {narrow})")
            }
        }
        Node::Ref(i) => format!("v{}", i - inputs),
        Node::Apply(op, args) => {
            let a = expr(&args[0], spec);
            let b = args.get(1).map(|e| expr(e, spec)).unwrap_or_default();
            use Op::*;
            match op {
                Add | Sub | Mul | Div | Rem => {
                    let function = match op {
                        Add => "add",
                        Sub => "sub",
                        Mul => "mul",
                        Div => "div",
                        _ => "rem",
                    };
                    format!("{function}({a},{b})?")
                }
                Neg => format!("neg({a})?"),
                Not => format!("i64::from(({a})==0)"),
                Min => format!("({a}).min({b})"),
                Max => format!("({a}).max({b})"),
                And => format!("i64::from(({a})!=0 && ({b})!=0)"),
                Or => format!("i64::from(({a})!=0 || ({b})!=0)"),
                Eq | Ne | Lt | Le | Gt | Ge => {
                    let sym = match op {
                        Eq => "==",
                        Ne => "!=",
                        Lt => "<",
                        Le => "<=",
                        Gt => ">",
                        _ => ">=",
                    };
                    format!("i64::from(({a}){sym}({b}))")
                }
                If => format!(
                    "(if ({a})!=0 {{ {b} }} else {{ {} }})",
                    expr(&args[2], spec)
                ),
                Query => format!("ctx.query({a},{b})?"),
                Count => format!("ctx.count({a})?"),
            }
        }
    }
}

fn table_index(t: &Table, s: &Spec) -> String {
    let mut terms = Vec::new();
    for k in &t.keys {
        let i = k.input;
        let raw = match &s.fields[i].domain {
            Domain::Bool => format!("x[{i}] as usize"),
            Domain::Num(lo, _) => {
                // The host has already validated the original value. The
                // difference lies in 0..4096, even at i64::MIN and i64::MAX.
                let width = if k.size <= 256 { "u8" } else { "u16" };
                format!("(x[{i}].wrapping_sub({lo}i64) as {width} as usize)")
            }
            Domain::Text(opts) => {
                let arms = opts
                    .iter()
                    .enumerate()
                    .map(|(j, v)| format!("{v}=>{j}usize,"))
                    .collect::<String>();
                format!("(match x[{i}]{{{arms}_=>return Err(\"文本选项越界\")}})")
            }
        };
        terms.push((k.size, raw));
    }
    terms
        .into_iter()
        .fold(String::from("0usize"), |old, (size, val)| {
            format!("({old}*{size}+{val})")
        })
}
fn storage(values: &[i64]) -> &'static str {
    let lo = *values.iter().min().expect("nonempty domain");
    let hi = *values.iter().max().expect("nonempty domain");
    for (name, left, right) in [
        ("u8", 0, 255),
        ("i8", -128, 127),
        ("u16", 0, 65535),
        ("i16", -32768, 32767),
        ("u32", 0, u32::MAX as i64),
        ("i32", i32::MIN as i64, i32::MAX as i64),
    ] {
        if lo >= left && hi <= right {
            return name;
        }
    }
    "i64"
}

// Only total, exhaustively evaluated knowledge can be removed. A direct
// expression that could trap must still execute even when its value is unused.
fn materialized(engine: &Engine<'_>) -> Vec<bool> {
    fn visit(e: &Expr, inputs: usize, live: &mut [bool]) {
        match &e.kind {
            Node::Ref(i) if *i >= inputs => live[i - inputs] = true,
            Node::Apply(_, args) => {
                for a in args {
                    visit(a, inputs, live)
                }
            }
            _ => {}
        }
    }
    let p = engine.optimized();
    let mut live = vec![false; p.bindings.len()];
    let n = p.spec.fields.len();
    for (expr, _) in &p.checks {
        visit(expr, n, &mut live);
    }
    for (i, b) in p.bindings.iter().enumerate() {
        if matches!(engine.plans[i], Plan::Direct(_)) {
            live[i] = true;
            visit(&b.expr, n, &mut live);
        }
    }
    live
}
fn strings(values: &[String]) -> String {
    values
        .iter()
        .map(|s| format!("{s:?}.to_owned(),"))
        .collect()
}

pub(crate) fn spec_code(s: &Spec) -> String {
    let mut code = format!(
        "pub fn spec()->Spec{{Spec{{name:{:?}.to_owned(),intent:{:?}.to_owned(),revision:{:?}.to_owned(),documents:{},\n",
        s.name, s.intent, s.revision, s.documents
    );
    if let Some(set) = &s.series {
        let keys = set
            .keys
            .iter()
            .map(|k| format!("Key::{k:?},"))
            .collect::<String>();
        let write = set
            .write
            .map(|w| {
                format!(
                    "Some(EditRule{{at:{},value:{},when:{}}})",
                    w.at, w.value, w.when
                )
            })
            .unwrap_or_else(|| "None".into());
        writeln!(code,"series:Some(Series{{name:{:?}.to_owned(),max:{},initial:vec!{:?},keys:vec![{keys}],write:{write}}}),",
            set.name,set.max,set.initial).unwrap();
    } else {
        code.push_str("series:None,\n");
    }
    code.push_str("fields:vec![\n");
    for f in &s.fields {
        let dom = match &f.domain {
            Domain::Text(t) => format!("Text(vec!{t:?})"),
            d => format!("{d:?}"),
        };
        writeln!(
            &mut code,
            "Field{{name:{:?}.to_owned(),domain:Domain::{dom}}},",
            f.name
        )
        .unwrap();
    }
    code.push_str("],outputs:vec![\n");
    for o in &s.outputs {
        writeln!(
            &mut code,
            "Output{{name:{:?}.to_owned(),ty:Ty::{:?},evidence:{}}},",
            o.name, o.ty, o.evidence
        )
        .unwrap();
    }
    writeln!(
        &mut code,
        "],texts:vec![{}],vetoes:vec![{}],tests:vec![{}],examples:vec![",
        strings(&s.texts),
        strings(&s.vetoes),
        strings(&s.tests)
    )
    .unwrap();
    for x in &s.examples {
        writeln!(&mut code, "vec!{x:?},").unwrap();
    }
    code.push_str("]}}\n");
    code
}

fn key_code(key: &crate::stream::Key) -> String {
    match key {
        crate::stream::Key::Fixed(n) => format!("{n}u16"),
        crate::stream::Key::Field(i) => format!("x[{i}] as u16"),
        crate::stream::Key::Shift(i, k) => format!("(x[{i}]+({k}i64)) as u16"),
    }
}
pub fn kernel_source(engine: &Engine<'_>) -> String {
    let p = engine.optimized();
    let n = p.spec.fields.len();
    let m = p.spec.outputs.len();
    let mut body = String::from(
        "// Generated by U 0.4. Internal kernel, inputs validated by the host.\nuse super::runtime::*;\n",
    );
    body.push_str(&spec_code(&p.spec));
    let live = materialized(engine);
    for (i, plan) in engine.plans.iter().enumerate() {
        if !live[i] {
            continue;
        }
        if let Plan::Lookup(t) = plan {
            writeln!(
                &mut body,
                "static T{i}:[{};{}]={:?};",
                storage(&t.values),
                t.values.len(),
                t.values
            )
            .unwrap();
        }
    }
    writeln!(
        &mut body,
        "#[inline]\nfn compute(ctx:&mut Cache<'_>,x:&[i64;{n}])->Result<Reply<{m}>,Fault>{{"
    )
    .unwrap();
    for (i, (e, _)) in p.guards.iter().enumerate() {
        writeln!(
            &mut body,
            "if ({})==0 {{return Ok(Reply{{status:-{},values:[0;{m}]}});}}",
            expr(e, &p.spec),
            i + 1
        )
        .unwrap();
    }
    if let Some(set) = &p.spec.series {
        body.push_str("let pool=ctx.pool.as_deref_mut().ok_or(\"未绑定集合\")?;\n");
        if let Some(w) = set.write {
            writeln!(
                body,
                "if x[{}]!=0 {{ pool.propose(x[{}],x[{}])?; }}",
                w.when, w.at, w.value
            )
            .unwrap();
        }
        if let Some(proof) = engine.proof.limit {
            writeln!(
                body,
                "if pool.exceeds({},x[{}]){{return Ok(Reply{{status:{},values:[0;{m}]}});}}",
                key_code(&proof.key),
                proof.field,
                proof.status
            )
            .unwrap();
        }
        if set.keys.is_empty() {
            body.push_str("let q0=crate::stream::Observation{len:pool.values().len() as i64,..Default::default()};\n");
        }
        for (j, key) in set.keys.iter().enumerate() {
            let v = key_code(key);
            if set.keys.len() == 1 {
                writeln!(body, "let q0=pool.single::<{}>({v});", set.write.is_none()).unwrap();
            } else {
                writeln!(body, "pool.probe({j},{v});").unwrap();
            }
        }
        if set.keys.len() > 1 {
            for j in 0..set.keys.len() {
                writeln!(body, "let q{j}=pool.facts[{j}];").unwrap();
            }
        }
    }
    let mut out = Vec::new();
    for (i, b) in p.bindings.iter().enumerate() {
        if !live[i] {
            continue;
        }
        let code = match &engine.plans[i] {
            Plan::Lookup(t) => format!("i64::from(T{i}[{}])", table_index(t, &p.spec)),
            Plan::Direct(_) => expr(&b.expr, &p.spec),
        };
        writeln!(&mut body, "let v{i}:i64={code}; // U line {}", b.line).unwrap();
        if b.role != Role::Know {
            out.push(format!("v{i}"));
        }
    }
    for (i, (e, _)) in p.checks.iter().enumerate() {
        writeln!(
            &mut body,
            "if ({})==0 {{return Ok(Reply{{status:{},values:[0;{m}]}});}}",
            expr(e, &p.spec),
            i + 1
        )
        .unwrap();
    }
    writeln!(
        &mut body,
        "Ok(Reply{{status:0,values:[{}]}})\n}}",
        out.join(",")
    )
    .unwrap();
    let on_success = if p
        .spec
        .series
        .as_ref()
        .is_some_and(|s| s.write.is_some() || s.keys.len() > 1)
    {
        "else{ctx.commit();}"
    } else {
        ""
    };
    writeln!(
        &mut body,
        "#[inline(always)]\npub(crate) fn step(ctx:&mut Cache<'_>,x:&[i64;{n}])->Result<Reply<{m}>,Fault>{{
        let r=compute(ctx,x);
        if !matches!(&r, Ok(row) if row.status==0){{ctx.clear();}}{on_success}
        r
    }}"
    )
    .unwrap();
    body
}

pub fn native_source(engine: &Engine<'_>) -> String {
    let mut text = String::from(
        "#![allow(dead_code,unused_imports,unused_variables,unused_parens)]\n#![forbid(unsafe_code)]\nmod stream {\n",
    );
    text.push_str(include_str!("stream.rs"));
    text.push_str("\n}\nmod runtime {\n");
    text.push_str(include_str!("runtime.rs"));
    text.push_str("\n}\nmod race {\n");
    text.push_str(include_str!("race.rs"));
    text.push_str("\n}\nmod original {\n");
    text.push_str(&kernel_source(
        &crate::compile_plain(engine.program).expect("original is valid"),
    ));
    text.push_str("\n}\nmod generated {\n");
    text.push_str(&kernel_source(engine));
    text.push_str(r#"
}
fn execute()->Result<i32,String>{
    let spec=generated::spec();
    let args:Vec<_>=std::env::args().skip(1).collect();
    if args==["--help"]{
        println!("{} · {}\n[--input data.tsv|-] [--doc file ...] [--base file] [--plan auto|scan|delta|tree|bank | --advice file | --profile file] [--audit-every N] [--trace] [--stats]\n--tune [-o plan] [--base file] [--input data.tsv]",spec.name,spec.intent);
        return Ok(0);
    }
    if args.first().map(String::as_str)==Some("--tune"){
        let (dest,rest)=if args.get(1).map(String::as_str)==Some("-o"){
            (Some(args.get(2).ok_or("-o 缺少计时建议路径")?.as_str()),&args[3..])
        }else{(None,&args[1..])};
        return race::calibrate(&spec,&runtime::Opt::parse(rest)?,generated::step,original::step,dest)
    }
    let opts=runtime::Opt::parse(&args)?;
    let docs=opts.books(&spec)?;
    runtime::drive(&spec,&opts,&docs,|ctx,row,_|{
        let x=row.try_into().map_err(|_|"输入数量错误")?;
        generated::step(ctx,x).map(runtime::Frame::from).map_err(str::to_owned)
    })
}
fn main(){
    std::process::exit(match execute(){Ok(n)=>n,Err(e)=>{eprintln!("U · {e}");2}})
}
"#);
    text
}
