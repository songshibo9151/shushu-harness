# U 0.8 · 知行

[中文](README.zh-CN.md) · [Project](../README.md) · [U 0.5](../u/) · [Decision example](examples/今天的选择.u) · [Try the replay](https://songshibo9151.github.io/shushu-harness/commitment.html?lang=en&case=1111)

When the method changes, does the original decision still hold? Here are two ways to express one commitment, checked against the same small set of inputs.

| Path | U 0.5 · portable study | U 0.8.0 · self-hosted tools |
| --- | --- | --- |
| Start | Root Cargo workspace | This directory’s `build.zsh` |
| Runtime | Rust on Linux or macOS | Apple Silicon Mac, a system assembly adapter and native U tools |
| Source | [Separate the decisions](../experiments/02-renewal/03-分别判断.u) | [Today’s choices](examples/今天的选择.u) |
| Question | Which counterexamples survive a revision? | Which computations can be reused? What evidence is missing? |

The two dialects have different syntax. The portable host still uses U 0.5. The native toolchain is optional.

## Try it without installing U

From the repository root, using Rust 1.90 or later, run

```sh
cargo run --locked -q -p ulang -- prove experiments/02-renewal/03-分别判断.u
cargo run --locked -q --example orchestrate -- --reference
```

The first command exhausts 24 inputs. The second prints one row group per case for comparison with the [recorded native output](../samples/u08-choices.txt). The fields are case number, stale permission, permission to publish the independent draft and permission to recall the idea. Zero means no. Case 20 keeps the idea available while withholding the draft. Case 3 reverses both decisions. The draft must be independent of the sketch.

## Rebuild from text

Use macOS on Apple Silicon, zsh, Xcode Command Line Tools and a working `/usr/bin/python3`. Review the sources first and only run trusted code. Start at the repository root. The build requires a fresh destination and puts its output outside the checkout.

```sh
work="$(mktemp -d)"
./u08/build.zsh "$work/U"
cd "$work/U"
./u 版本
./u 运行 examples/初见.u
./u 运行 examples/今天的选择.u
./u 验证
```

The [seed interpreter](bootstrap/seed.py) handles just two trusted U sources. System tools assemble the [Darwin adapter](runtime/darwin.s). The [compiler](src/编译器.u), [executable packer](src/成器.u) and [checker](src/验谱.u) are written in U. The build compares the second and third native generations byte for byte on the same machine. It then builds the remaining tools for a total of 32 locally signed executables. The tree distributes source only, with no prebuilt adapter, binaries or desktop app.

To rebuild, run the native checks and compare with the Rust workspace in one command, run `sh scripts/check-u08.sh` from the repository root. This joint check also requires Cargo. The ordinary `sh scripts/check.sh` compares with a saved native result. Agreement on 48 decisions across 24 synthetic inputs says nothing about arbitrary programs or byte identity across machines.

## Three experiments

1. **一体反身 · Check the method against the definition.** Give [a transition rule](induction/problems/双确认.问) and synthetic input to `./创法`. Generate an algorithm within the declared search space and check it separately.
2. **太极双升 · Balance today’s cost against future reuse.** Run `tools/知识演示.zsh`. A retained summary answers a second question. A third question needs more information. The original holder can supply the missing evidence.
3. **知行合一 · Compare the claim with the outcome.** Run `./u 运行 examples/撤销与复用.u`. A rejected update restores the total and the ordered result. Run `tools/回声演示.zsh` to see why the order of two history segments matters.

## Give U a small problem

In the newly built workspace, create a short synthetic byte stream, ask U to derive a method and verify it.

```sh
trial="$(mktemp -d)"
printf '\120\121\133\110\144' > "$trial/input"
./创法 学习 induction/problems/双确认.问 "$trial/input" -o "$trial/method"
./创法 核证 induction/problems/双确认.问 "$trial/method"
```

[Language notes](language.md) · [Worked derivation](docs/创造算法.md) · [Reusing evidence](reuse.md) · [Three-role handoff](../docs/en/orchestration.md)

Treat retained summaries as potentially sensitive. The tools only address bounded computations. A matching digest cannot establish who supplied an input or authorized its use.
