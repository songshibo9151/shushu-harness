//! Measure the front end separately. No disk access or rustc in the timed loop.
use std::hint::black_box;
use std::time::Instant;
fn main() {
    println!("case\tround\tns");
    for (name, source) in [
        ("port", include_str!("全港调拨.u")),
        ("layout", include_str!("行宽预演.u")),
        ("switch", include_str!("反身换路.u")),
        ("two", include_str!("双仓验收.u")),
    ] {
        for _ in 0..5 {
            let p = ulang::parse(source).unwrap();
            black_box(ulang::kernel_source(&ulang::compile(&p).unwrap()));
        }
        let mut samples = Vec::with_capacity(101);
        for _ in 0..101 {
            let start = Instant::now();
            let program = ulang::parse(black_box(source)).unwrap();
            let compiled = ulang::compile(&program).unwrap();
            let output = ulang::kernel_source(&compiled);
            black_box(&output);
            samples.push(start.elapsed().as_nanos());
        }
        for (i, ns) in samples.into_iter().enumerate() {
            println!("{name}\t{i}\t{ns}");
        }
    }
}
