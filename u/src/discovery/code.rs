use super::{Checked, Problem, shape::Shape};
use crate::{
    Role, emit,
    runtime::{Domain, Field, Spec},
};
use std::fmt::Write as _;

impl Checked<'_> {
    pub fn explain(&self) -> String {
        let c = &self.data;
        let mut out = String::new();
        let mut sum = vec![];
        for (i, t) in c.terms.iter().enumerate() {
            let b = Shape::infer(&t.b).pretty("x");
            let a = Shape::infer(&t.a).pretty("k");
            writeln!(&mut out, "S{} = Σ({b})", i + 1).unwrap();
            sum.push(format!("({a})·S{}", i + 1))
        }
        let lhs = if c.scale == 1 {
            "Σf".into()
        } else {
            format!("{}·Σf", c.scale)
        };
        let dot = if sum.is_empty() {
            "0".into()
        } else {
            sum.join(" + ")
        };
        if c.exact() {
            writeln!(out, "{lhs} = {dot}").unwrap()
        } else {
            let r = |i: usize| {
                Shape::infer(&c.residual.iter().map(|row| row[i]).collect::<Vec<_>>()).pretty("k")
            };
            writeln!(out, "{lhs} = {dot} + Σr\n{} ≤ r(x,k) ≤ {}", r(0), r(1)).unwrap();
            if let Some(table) = &self.dual {
                writeln!(out, "{lhs} ≤ ({})·S1", Shape::infer(table).pretty("k")).unwrap()
            }
            if let Some(table) = &self.ceiling {
                writeln!(out, "Σf ≤ Σ({})", Shape::infer(table).pretty("x")).unwrap()
            }
        }
        if self.support {
            out.push_str("若当前上限为 M、正值项数为 C，则 M·Σf ≥ f(M,k)·Σx，Σf ≤ C·f(M,k)。\n");
        }
        if self.curve {
            out.push_str("参数方向的增量非负且递减，可用最近两个精确点的弦和斜率继续判定。\n")
        }
        out
    }
}

// Reuse the scalar U front end for the original term. No identifiers or code
// from the U text are spliced into Rust.
pub(super) fn item(p: &Problem<'_>) -> String {
    if let Some(body) = &p.term {
        let spec = Spec {
            fields: [p.nx, p.nk]
                .into_iter()
                .map(|n| Field {
                    name: String::new(),
                    domain: Domain::Num(0, (n - 1) as i64),
                })
                .collect(),
            ..Spec::default()
        };
        format!(
            "let x=[i64::from(v),i64::from(k)];Ok({})",
            emit::expr(body, &spec)
        )
    } else {
        "Ok(i64::from(v.min(k)))".into()
    }
}
pub(super) fn kernel(p: &Problem<'_>, cert: Option<&Checked<'_>>) -> String {
    let s = &p.program.spec;
    let mut body="// U4: typed event ABI. Rebuild from original source and checked proof.\nuse super::runtime;\nuse super::runtime::*;\nmod machine {\n".to_owned();
    body.push_str(include_str!("machine.rs"));
    body.push_str("\n}\nuse machine::{Formula,Machine};\n");
    body.push_str(&emit::spec_code(s));
    let data = cert.map(|c| &c.data);
    let n = data.map_or(0, |c| c.terms.len());
    let mut summarizer = String::new();
    let mut features = vec![];
    let mut weights = vec![];
    let mut bounds = vec![];
    let mut constant = vec![];
    let mut reductions = vec![];
    let mut cap = u32::MAX;
    if let Some(c) = data {
        if cert.is_some_and(|v| v.nonnegative_tail) {
            summarizer.push_str("fn nonnegative_tail(&self)->bool{true}\n");
        }
        for (i, t) in c.terms.iter().enumerate() {
            let shape = Shape::infer(&t.b);
            let f = shape.rust("v", p.nx, &mut body, &format!("B{i}"));
            features.push(f.clone());
            weights.push(Shape::infer(&t.a).rust("k", p.nk, &mut body, &format!("A{i}")));
            let max = t.b.iter().copied().max().unwrap();
            if t.b.iter().all(|&v| v >= 0) && max <= i64::from(u32::MAX) && max > 0 {
                cap = cap.min(u32::MAX / (max as u32));
            } else {
                cap = 0
            }
            if let Shape::Constant(value) = shape {
                constant.push(format!("out[{i}]=data.len() as i64*({value}i64);"))
            } else {
                reductions.push((i, f));
            }
        }
        for (i, t) in [&c.residual, &c.unseen].into_iter().enumerate() {
            for j in 0..2 {
                let vals = t.iter().map(|v| v[j]).collect::<Vec<_>>();
                bounds.push(Shape::infer(&vals).rust("k", p.nk, &mut body, &format!("L{i}_{j}")));
            }
        }
        if cap > 0 {
            // The verifier bounds every term. len*max <= u32::MAX on a
            // chunk, so the wrapping additions are also exact in Z.
            let chunk = cap.min(1 << 19);
            write!(
                summarizer,
                "#[inline] fn summarize(&self,data:&[u16])->[i64;{n}]{{let mut out=[0i64;{n}];"
            )
            .unwrap();
            for stmt in constant {
                summarizer.push_str(&stmt)
            }
            if !reductions.is_empty() {
                write!(
                    summarizer,
                    "for part in data.chunks({chunk}){{let mut q=[0u32;{n}];for &v in part{{"
                )
                .unwrap();
                for (i, f) in &reductions {
                    write!(summarizer, "q[{i}]=q[{i}].wrapping_add(({f}) as u32);").unwrap()
                }
                summarizer.push('}');
                for (i, _) in reductions {
                    write!(summarizer, "out[{i}]+=i64::from(q[{i}]);").unwrap()
                }
                summarizer.push('}')
            }
            summarizer.push_str("out}\n");
        }
    } else {
        bounds = vec!["0".into(); 4]
    }
    if let Some(rate) = cert.and_then(|c| c.dual.as_ref()) {
        let code = Shape::infer(rate).rust("k", p.nk, &mut body, "DUAL");
        writeln!(
            summarizer,
            "fn upper_rate(&self,k:u16)->Option<i64>{{Some({code})}}"
        )
        .unwrap()
    }
    if let Some(axis) = cert.and_then(|c| c.ceiling.as_ref()) {
        if cert.is_some_and(|c| c.curve) {
            writeln!(
                summarizer,
                "fn curve(&self)->Option<u16>{{Some({})}}",
                p.nk - 1
            )
            .unwrap()
        }
        if cert.is_some_and(|c| c.support) {
            summarizer.push_str("fn support(&self)->bool{true}\n")
        }
        let code = Shape::infer(axis).rust("v", p.nx, &mut body, "CEILING");
        writeln!(
            summarizer,
            "fn has_ceiling(&self)->bool{{true}}\nfn ceiling(&self,v:u16)->i64{{{code}}}"
        )
        .unwrap();
        if axis.iter().all(|&v| (0..=65535).contains(&v)) {
            writeln!(summarizer,"fn ceiling_sum(&self,data:&[u16])->i64{{data.chunks(65536).map(|chunk|i64::from(chunk.iter().fold(0u32,|s,&v|s.wrapping_add(({code}) as u32)))).sum()}}").unwrap()
        }
    }
    let cap_code = if p.term.is_none() {
        format!(
            r#"
        fn cap_max(&self)->Option<u16>{{Some({})}}
        fn point(&self,data:&[u16],k:u16)->Result<(i64,i64),Fault>{{
            let (mut total,mut slope)=(0i64,0i64);
            for block in data.chunks(65536){{
                let (mut qty,mut count)=(0u32,0u32);
                for &v in block{{
                    qty=qty.wrapping_add(u32::from(v.min(k)));
                    count=count.wrapping_add(u32::from(v>=k));
                }}
                total+=i64::from(qty);slope+=i64::from(count)
            }} Ok((total,if k==0{{0}}else{{slope}}))
        }}
        fn direct(&self,data:&[u16],k:u16)->ResultV{{
            let mut sum=0i64;
            for block in data.chunks(65536){{
                let n=block.iter().fold(0u32,|s,&v|s.wrapping_add(u32::from(v.min(k))));
                sum+=i64::from(n)
            }} Ok(sum)
        }}"#,
            p.nx - 1
        )
    } else {
        String::new()
    };
    writeln!(
        body,
        r#"
pub struct Model;
impl Formula<{n}> for Model{{
    fn enabled(&self)->bool{{{enabled}}}
    fn scale(&self)->i64{{{scale}}}
    fn exact(&self)->bool{{{exact}}}
    #[inline] fn item(&self,v:u16,k:u16)->ResultV{{{item}}}
    #[inline] fn feature(&self,v:u16)->[i64;{n}]{{[{feats}]}}
    #[inline] fn coeff(&self,k:u16)->[i64;{n}]{{[{coefs}]}}
    #[inline] fn bounds(&self,k:u16)->[i64;4]{{[{intervals}]}}
    {summarizer}
    {cap_code}
}}
pub type State=Machine<Model,{n}>;
pub fn new(data:Vec<u16>)->State{{Machine::new(Model,data)}}
"#,
        enabled = data.is_some(),
        scale = data.map_or(1, |c| c.scale),
        exact = data.is_some_and(|c| c.exact()),
        item = item(p),
        feats = features.join(","),
        coefs = weights.join(","),
        intervals = bounds.join(",")
    )
    .unwrap();

    event_body(p, &mut body);
    if data.is_some() {
        writeln!(body,r#"
pub fn replay()->Result<(),String>{{
    let f=Model;
    for k in 0..={kmax}u16{{
        let a=f.coeff(k);
        let [l,h,u,v]=f.bounds(k);
        for x in 0..={xmax}u16{{
            let target=i128::from(f.item(x,k)?)*i128::from(f.scale());
            if let Some(end)=f.curve(){{
                let y=f.item(x,k)?;
                if (k==0 && y!=0) || (k==end && y!=i64::from(x)) || (k>0 && y<f.item(x,k-1)?)
                  || (k>=2 && y-f.item(x,k-1)?>f.item(x,k-1)?-f.item(x,k-2)?){{return Err("曲线前提不成立".into())}}
            }}
            if f.support(){{
                let cur=i128::from(f.item(x,k)?);
                let prev=i128::from(f.item(x.saturating_sub(1),k)?);
                let z=i128::from(x);
                if f.ceiling(x)!=i64::from(x) || (z==0 && cur!=0) || prev>cur || prev*z<cur*(z-1){{
                    return Err("动态界前提不成立".into())
                }}
            }}
            if f.has_ceiling() && f.item(x,k)?>f.ceiling(x){{return Err("补充上界不成立".into())}}
            if let Some(rate)=f.upper_rate(k) && let Some(&b)=f.feature(x).first()
             && target>i128::from(rate)*i128::from(b){{return Err("上界斜率不成立".into())}}
            let dot:i128=f.feature(x).iter().zip(a).map(|(&b,w)|i128::from(b)*i128::from(w)).sum();
            if (f.nonnegative_tail() && (l<0 || u<0)) || !(l.into()..=h.into()).contains(&(target-dot)) || !(u.into()..=v.into()).contains(&target)
             || (f.exact() && dot!=target){{return Err(format!("生成代码反例 x={{x}}, k={{k}}"))}}
        }}
    }}
    let axis:Vec<u16>=(0..={xmax}u16).collect();
    let mut plain=[0i64;{n}];
    for &x in &axis{{for (s,v) in plain.iter_mut().zip(f.feature(x)){{*s+=v}}}}
    if plain!=f.summarize(&axis){{return Err("生成的归约不匹配".into())}}
    if f.has_ceiling() && axis.iter().map(|&x|f.ceiling(x)).sum::<i64>()!=f.ceiling_sum(&axis){{return Err("上界归约不匹配".into())}}
    println!("原生代码复查通过 · {cells} 格"); Ok(())
}}"#,xmax=p.nx-1,kmax=p.nk-1,cells=p.nx*p.nk).unwrap()
    } else {
        body.push_str("pub fn replay()->Result<(),String>{Err(\"逐项原式没有优化证书\".into())}\n")
    }
    body
}

pub fn native(kernel: &str) -> String {
    render_native(kernel, false)
}
pub(super) fn render_native(kernel: &str, trace: bool) -> String {
    let mut s="#![forbid(unsafe_code)]\n#![allow(dead_code,unused_parens,unused_variables,unused_imports,unused_mut)]\nmod stream{\n".to_owned();
    s.push_str(include_str!("../stream.rs"));
    s.push_str("\n}\nmod runtime{\n");
    s.push_str(include_str!("../runtime.rs"));
    s.push_str("\n}\nmod generated{\n");
    s.push_str(kernel);
    s.push_str(r#"
}
fn run()->Result<i32,String>{
    let args:Vec<_>=std::env::args().skip(1).collect();
    if args==["--replay"]{generated::replay()?;return Ok(0)}
    if args==["--help"]{println!("[--base file] [--input file|-] [--trace] [--stats] | --replay");return Ok(0)}
    let opt=runtime::Opt::parse(&args)?;
    let spec=generated::spec();
    let mut state=generated::new(spec.series.as_ref().unwrap().load(opt.base.as_deref())?);
"#);
    if trace {
        s.push_str(
            r#"    let mut seq=0usize;
    let rc=runtime::drive_fold(&spec,&opt,|row|{
        let x=row.try_into().map_err(|_|"事件宽度错误")?;
        let got=generated::step(&mut state,x);
        seq+=1;
        if opt.trace{eprintln!("{}",state.trace(seq))}
        got.map(runtime::Frame::from).map_err(str::to_owned)
    })?;
"#,
        );
    } else {
        s.push_str(
            r#"    let rc=runtime::drive_fold(&spec,&opt,|row|{
        let x=row.try_into().map_err(|_|"事件宽度错误")?;
        generated::step(&mut state,x).map(runtime::Frame::from).map_err(str::to_owned)
    })?;
"#,
        );
    }
    s.push_str(
        r#"    if opt.trace||opt.stats{state.stats.show()}
    Ok(rc)
}
fn main(){std::process::exit(match run(){Ok(n)=>n,Err(e)=>{eprintln!("U · {e}");2}})}
"#,
    );
    s
}

pub(super) fn event_body(p: &Problem<'_>, body: &mut String) {
    let s = &p.program.spec;
    let inputs = s.fields.len();
    let outputs = s.outputs.len();
    let head = format!("(state:&mut State,x:&[i64;{inputs}])->Result<Reply<{outputs}>,Fault>");
    writeln!(body, "#[inline(always)] fn evaluate{head}{{").unwrap();
    for (i, (e, _)) in p.program.guards.iter().enumerate() {
        writeln!(
            body,
            "if ({})==0{{return Ok(Reply{{status:-{},values:[0;{outputs}]}})}}",
            emit::expr(e, s),
            i + 1
        )
        .unwrap()
    }
    if let Some(w) = s.series.as_ref().unwrap().write {
        writeln!(
            body,
            "if x[{}]!=0{{state.propose(x[{}],x[{}],{})?;}}",
            w.when,
            w.at,
            w.value,
            p.nx - 1
        )
        .unwrap()
    }
    let mut outs = vec![];
    for (j, b) in p.program.bindings.iter().enumerate() {
        let val = if j == p.slot {
            let t = p.goal.map_or("None".into(), |i| format!("Some(x[{i}])"));
            format!("state.fold(x[{}] as u16,{t})?", p.param)
        } else {
            emit::expr(&b.expr, s)
        };
        writeln!(body, "let v{j}:i64={val};").unwrap();
        if b.role != Role::Know {
            outs.push(format!("v{j}"))
        }
    }
    for (i, (e, _)) in p.program.checks.iter().enumerate() {
        writeln!(
            body,
            "if ({})==0{{return Ok(Reply{{status:{},values:[0;{outputs}]}})}}",
            emit::expr(e, s),
            i + 1
        )
        .unwrap()
    }
    writeln!(
        body,
        "Ok(Reply{{status:0,values:[{}]}})\n}}",
        outs.join(",")
    )
    .unwrap();
    writeln!(body,"#[inline(always)] pub fn step{head}{{let result=evaluate(state,x);state.finish(matches!(&result,Ok(row) if row.status==0));result}}").unwrap();
}
