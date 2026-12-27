# 03 · When to let a rule go

Run `cargo run -q --locked -- policy`. Inspect [six events](../../samples/policy.jsonl), the [expected JSON](../../samples/policy.expected.json) and the [scoring code](../../src/learning.rs).

The learner chooses a minimum tag overlap for reference recall. A label has an opaque sample ID, the number of matching tags, and a usefulness judgement supplied by an evaluator. The search compares thresholds 1 through 4. An improvement must reduce at least one error count and increase neither. A tie keeps the first successful threshold. Disjoint labels then test the candidate.

| Trial | Change | Probe errors before (irrelevant, missed) | After | Decision |
| --- | --- | --- | --- | --- |
| fit1 | 1 → 2 | 2, 0 | 0, 0 | Human adopts |
| fit2 | 2 → 3 | 1, 0 | 0, 1 | Rejected |

The human reverts fit1 as the context shifts. This restores threshold 1 and advances the policy generation. Pending proposals built under another generation cannot activate. [Tests](../../tests/protocol.rs) check the change in actual recall.

These small, deliberately chosen labels illustrate acceptance mechanics. A host needs independent labels, stable IDs, comparable conditions and a realistic sample size. An ID check cannot detect semantically duplicate examples. The policy changes reference recall only. Neither access control nor model parameters can change through this search.

**什么时候该舍？** 第二次尝试少召回了一条无关记忆，却也丢掉了一条有用记忆。两类错误分开记录，避免用一个总分掩盖损失。
