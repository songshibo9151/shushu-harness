//! U 0.5. Paths are host data, never commands from the U source.
mod algebra;
pub mod discovery;
mod emit;
mod learn;
pub use learn::study;
mod plan;
pub mod race;
pub mod runtime;
pub mod shared;
pub mod stream;
mod syntax;

pub use emit::{kernel_source, native_source};
pub use plan::{Audit, Engine, compile, compile_plain};
use runtime::{Cache, Frame, Spec, Ty};
pub use syntax::parse;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Neg,
    Not,
    And,
    Or,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    If,
    Min,
    Max,
    Query,
    Count,
}
#[derive(Clone, Debug, PartialEq, Eq)]
struct Expr {
    ty: Ty,
    kind: Node,
}
#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    Lit(i64),
    Ref(usize),
    Measure(Metric, usize),
    Enough(stream::Key, usize),
    Apply(Op, Vec<Expr>),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Metric {
    Total,
    Size,
    Capped,
    Reached,
    Below,
    Excess,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Know,
    Act,
    Evidence,
}
#[derive(Clone, Debug)]
struct Binding {
    role: Role,
    name: String,
    expr: Expr,
    line: usize,
}
#[derive(Debug, Clone)]
struct Task {
    name: String,
    start: usize,
    check: usize,
}
#[derive(Debug, Clone)]
pub struct Program {
    pub spec: Spec,
    window: Option<usize>,
    guards: Vec<(Expr, usize)>,
    bindings: Vec<Binding>,
    checks: Vec<(Expr, usize)>,
    tasks: Vec<Task>,
}

impl Program {
    pub fn task_names(&self) -> impl Iterator<Item = &str> {
        self.tasks.iter().map(|t| t.name.as_str())
    }
}

pub fn run(program: &Program, opts: &runtime::Opt, verify: bool) -> Result<i32, String> {
    let engine = compile(program)?;
    let docs = opts.books(&program.spec)?;
    let spec = &program.spec;
    let mut mirror: Option<Box<stream::Store>> = None;
    runtime::drive(spec, opts, &docs, |ctx, inputs, seq| {
        if verify
            && mirror.is_none()
            && let (Some(pool), Some(series)) = (&ctx.pool, &spec.series)
        {
            mirror = Some(Box::new(stream::Store::new(
                pool.values().to_vec(),
                series.max,
                series.write.is_some(),
                stream::Policy::Reference,
                0,
            )?));
        }
        let result = engine.step(ctx, inputs);
        if verify {
            let mut clean = Cache::new(&docs, &spec.texts);
            clean.pool = mirror.take();
            let original = engine.direct(&mut clean, inputs);
            let visible = |c: &Cache<'_>, f: &Result<Frame, String>| -> Result<String, String> {
                match f {
                    Ok(frame) => runtime::render(spec, c, frame, seq),
                    Err(e) => Err(e.clone()),
                }
            };
            if visible(ctx, &result) != visible(&clean, &original)
                || ctx.pool.as_ref().map(|v| v.values()) != clean.pool.as_ref().map(|v| v.values())
            {
                ctx.clear();
                return Err("反身核对不一致，本次结果已拦截".to_owned());
            }
            mirror = clean.pool.take();
        }
        result
    })
}
