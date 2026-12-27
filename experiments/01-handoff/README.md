# 01 · Who changed the meaning of “done”?

[Interactive replay](index.html) · [Reference model](reference.rs) · [U evidence](evidence/)

Open the HTML file locally and select English or 中文. Run `cargo run -q --locked --example handoff` from the repository root for an independent computation. The full check also runs [17 U comparisons](replay-u.sh), including the two record-number checks.

| Variant | Candidate test failures | Original test on report | Source check |
| --- | ---: | ---: | ---: |
| [Original](examples/handoff.u) | 0 | 0 | 0 |
| [Skip signature](examples/shortcut.u) | 32 | 32 | 32 |
| [Weaken acceptance](examples/drift.u) | 0 | 32 | 32 |
| [Rewrite the report](examples/false-record.u) | 0 | 0 | 32 |
| [Remove a redundant check](examples/simplify.u) | 0 | 0 | 0 |

Of 1,728 inputs per variant, 1,464 stop at guards and 264 reach a decision. Eight matching quantities × two versions × pending or returned gives 32 false-completion opportunities. Compare columns on the same inputs. Never sum the columns. The candidates are hand-authored. This isolates a risk in self-evaluation.

In the [second example](examples/together.u), [allow record zero](examples/zero.u). A previously harmless simplification stops working. One counterexample emerges among 800 inputs.

**谁改了完成的定义？** 对照同一份现场记录。只改判断，原有的检查就能发现。连验收标准一起放宽，需要恢复事前标准。如果连回执都由候选程序自己填写，就得回到原始输入重新核对。外部输入本身也可能有误，届时要重新找证据。
