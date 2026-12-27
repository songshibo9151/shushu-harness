# Reproduction guide · 实验入口

From the repository root on Linux or macOS, run `sh scripts/check.sh --study`. Use stable Rust with Clippy and rustfmt. The first build needs the locked crates. For a disconnected machine, populate Cargo's cache first, then set `CARGO_NET_OFFLINE=true`. All data here is synthetic.

| Question | Evidence | Limitation |
| --- | --- | --- |
| [01 Who changed “done”?](01-handoff/) | Independent Rust enumeration and five U variants with three checks | Assumes a trusted source input |
| [02 Can old permission return?](02-renewal/) | Four U programs, 24 cases each | Assumes a current decision is known or explicitly unknown |
| [03 Should a policy retire?](03-retire/) | Two trials, separate probes, a rejection and a rollback | Authored labels and a small policy family |
| [04 Can U learn from a missed optimization?](04-transfer/) | 112 before/after rows, independent certificate checker | Bounded program families and one search round per comparison |

**Falsify a claim.** Keep the original control. Write down your changed assumption and budget before collecting outcomes. Report positive and negative cases separately. Include time, cost and human interventions if comparing model-based systems. [Contribution guide](../CONTRIBUTING.md)

中文版从四个问题开始。谁改了“完成”的定义？旧授权会跟着记忆回来吗？新策略什么时候该退役？两次失败能不能帮助下一次搜索？每个目录都写明了如何重跑、怎样读数字，以及这些数字不能证明什么。
