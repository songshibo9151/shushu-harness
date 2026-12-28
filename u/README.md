# U 0.5 · 一体反身计算语言

[U 0.8 native toolchain](../u08/) · [0.8 知行与源码自举](../u08/README.zh-CN.md) · [Compare one promise across both versions](../samples/u08-choices.txt)

U is an experimental Chinese rule language for bounded computations. A source declares a purpose, input domains, guards, calculations, observations and independent acceptance rules. The CLI interprets U and can emit or compile Rust. `ucheck` checks a subset of optimization certificates against the source.

Run from the repository root.

```sh
cargo run --locked -p ulang -- check u/examples/第一句.u
cargo run --locked -p ulang -- explain u/examples/第一句.u
cargo run --locked -p ulang -- prove u/examples/第一句.u
cargo run --locked -p ulang -- verify u/examples/轮值结算.u
cargo test --locked -p ulang
```

| U | Meaning |
| --- | --- |
| 一体 / 发心 | Program name and declared intent. Intent is human-readable context. |
| 输入 / 集合 / 初值 | Bounded inputs and initial state |
| 守 | Guard evaluated before proceeding |
| 知 / 行 / 据 | Derived knowledge, visible output, reported evidence |
| 验 | Explicit acceptance predicate |
| 例 / 止 | A sample and the end of the program |

Try changing [the lower bound](examples/第一句.u) from 1 to 0. You should move from 792 inputs without a failed check to 800 inputs with one failure. Run `cargo run --locked -p ulang -- prove experiments/01-handoff/examples/zero.u` and expect status 3. The existing test should catch it. [Mixed inputs](examples/) · [State changes](tour/试调拨.u) · [Learning experiment](../experiments/04-transfer/)

`forge` generalizes verified search routes. `revise` adds a candidate after a deeper search on misses. `evolve` tests the resulting representation. `ucheck` checks the certificate for a concrete program. The claims are limited to declared operators and input ranges. No proof here covers the entire compiler. Review and isolate inputs before compiling generated code.

**中文。** 先写清原式，再让程序提出更便宜的算法，最后重新交给原式与独立检查器。发心供人阅读，真正约束执行的是输入域、守与验。遇到反例，先查输入前提和业务约定，不要为通过测试偷偷放宽验收。

使用 `cargo run --locked -p ulang -- --help` 查看完整命令。与早期本机包不同，本版从源码构建，不附预编译程序或私人数据。
