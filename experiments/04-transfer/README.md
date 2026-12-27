# 04 · A failure changes how U searches

[Source generator and assertions](../../u/examples/study.rs) · [112 paired results](results.csv) · [U language](../../u/)

Run in the repository root. The example looks next to the release build for the two binaries.

```sh
cargo build --release --locked -p ulang --bins
cargo run --release --locked -q -p ulang --example study > current.csv
diff -u experiments/04-transfer/results.csv current.csv
```

1. Generate eight seed programs from four authored families at periods 5 and 7. `forge --explore` builds a shared library of search rules.
2. Return two misses from the dual-period family (6, 8) to `revise`. Deeper search can generalize a route. Exclude these two cases from the main score.
3. Give each version one search round on the same 112 programs. Run `ucheck` on the resulting certificate and compare the program's example receipts against direct evaluation. An optimization hit means that the one-round search adopted a sparse recurrence. A miss still permits a fallback calculation.

| Split | Programs | Before | After |
| --- | ---: | ---: | ---: |
| Excluding feedback and edge cases | 94 | 88 | 92 |
| Feedback cases | 2 | 0 | 2 |
| Periods 17 and 19 | 16 | 0 | 0 |

No previous hit was lost in this run. The 94 are held out from the two-case revision step. The investigators knew the task families and evaluated earlier versions. The larger library may examine more candidates in a round. This is a controlled reproduction on a known family, not a blinded, equal-compute study. Do not extrapolate to speed, language superiority, real-world agent performance or general intelligence.

**让失败参与下一次搜索。** 本次复现逐项生成题目，独立检查优化证书，并比较程序内置样例的执行回执。排除回交的两题后，新增 4 次命中。超出范围的 16 题全部保留在表中。这里的“没命中”指未取得这类优化，原式仍可计算。
