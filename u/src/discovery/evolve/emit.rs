use super::super::code;
use super::{
    Problem,
    proof::{Checked, window},
};
use std::fmt::Write;

pub(super) fn kernel(p: &Problem<'_>, checked: &Checked) -> String {
    let cert = &checked.proof;
    let mut body="// U5. Original scalar, checked constants, online inference.\nuse super::runtime;\nuse super::runtime::*;\n".to_owned();
    for (name, file) in [
        ("bounds", include_str!("bounds.rs")),
        ("index", include_str!("index.rs")),
        ("law", include_str!("law.rs")),
        ("engine", include_str!("engine.rs")),
    ] {
        writeln!(body, "mod {name} {{\n{file}\n}}").unwrap();
    }
    let layout=cert.lift.as_ref().map_or_else(||"None".to_string(),|t|format!(
        "Some(index::Layout{{narrow:{},shift:{},scale:{},gain:{},bits:{},rank:{},uniform:{},constant_row:{},weights:&{:?},a:&{:?},b:&{:?}}})",
        t.narrow,t.shift,t.scale,t.gain,t.bits,t.rank,t.uniform,t.constant_row,t.weights,t.a,t.b));
    let (reduce, verify_basis) = cert
        .lift
        .as_ref()
        .filter(|z| z.gain == 0)
        .map(|l| super::reduce::emit(l, &mut body))
        .unwrap_or_default();
    body.push_str(&crate::emit::spec_code(&p.program.spec));
    writeln!(
        body,
        r#"
use engine::{{Engine,Formula,Basis}};
pub struct Model;
static OFFSETS:&[u32]=&{offsets:?};
static CELL:&[(u16,i64)]=&{cells:?};
const POLY:&[i64]=&{mask:?};
#[inline(always)] fn raw(v:u16,k:u16)->ResultV{{{raw}}}
impl Formula for Model{{
    {reduce}
    #[inline(always)] fn basis(&self)->Basis<'_>{{
        Basis{{nx:{nx},nk:{nk},window:{window},cap:{cap},poly:POLY,offsets:OFFSETS,cells:CELL,lift:{layout}}}
    }}
    #[inline(always)] fn item(&self,x:u16,k:u16)->i64{{raw(x,k).expect("checked scalar")}}
}}
pub type State=Engine<Model>;
pub fn new(data:Vec<u16>)->State{{Engine::new(Model,data)}}
"#,
        offsets = cert.offsets,
        cells = cert.cells,
        mask = cert.poly,
        raw = code::item(p),
        nx = p.nx,
        nk = p.nk,
        window = window(p),
        cap = cert.cap
    )
    .unwrap();
    code::event_body(p, &mut body);
    body.push_str(
        r#"
pub fn replay()->Result<(),String>{
    let b=Model.basis();
"#,
    );
    body.push_str(&verify_basis);
    body.push_str(r#"
    let d=POLY.len()-1;
    let mut cap=true;
    for k in 0..b.nk{
        let mut pos=b.offsets[k] as usize;
        let end=b.offsets[k+1] as usize;
        for x in 0..b.nx{
            let actual=raw(x as u16,k as u16)?;
            if i128::from(actual).abs()*crate::stream::MAX_ITEMS as i128>i64::MAX as i128{return Err("超出安全范围".into())}
            if let Some(l)=b.lift && !l.matches(x,k,actual){return Err(format!("生成索引反例 x={x}, k={k}"))}
            cap&=actual==x.min(k) as i64;
            if d>0 && k>=d{
                let mut v=i128::from(actual);
                for (i,&c) in POLY.iter().enumerate().skip(1){
                    if c!=0{v+=i128::from(c)*i128::from(raw(x as u16,(k-i) as u16)?)}
                }
                let want=if pos<end&&CELL[pos].0 as usize==x{pos+=1;CELL[pos-1].1}else{0};
                if v!=i128::from(want){return Err(format!("生成代码反例 x={x}, k={k}"))}
            }
        }
        if pos!=end{return Err("未核完校正列".into())}
    }
    if cap!=b.cap{return Err("裁切前提错误".into())}
    println!("原生代码复查通过 · {} 格",b.nx*b.nk);
    Ok(())
}
"#);
    body
}
