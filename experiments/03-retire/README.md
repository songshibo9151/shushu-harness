# 03 · When to let a rule go

Run `cargo run -q --locked -- policy`. Inspect [six events](../../samples/policy.jsonl), the [expected JSON](../../samples/policy.expected.json) and the [scoring code](../../src/learning.rs).

The learner chooses a minimum tag overlap for reference recall. A label has an opaque sample ID, the number of matching tags, and a usefulness judgement supplied by an evaluator. The search compares thresholds 1 through 4. An improvement must reduce at least one error count and increase neither. A tie keeps the first successful threshold. Disjoint labels then test the candidate.

| Trial | Change | Probe errors before (irrelevant, missed) | After | Decision |
| --- | --- | --- | --- | --- |
| fit1 | 1 → 2 | 2, 0 | 0, 0 | Human adopts |
| fit2 | 2 → 3 | 1, 0 | 0, 1 | Rejected |

The human reverts fit1 as the context shifts. This restores threshold 1 and advances the policy generation. Pending proposals built under another generation cannot activate. [Tests](../../tests/protocol.rs) check the change in actual recall.

**A counterexample to deployment.** Threshold 2 suppresses every one-tag query, including a useful one. The [regression test](../../tests/protocol.rs) shows the same record disappearing for `delivery`, remaining visible for `delivery,evidence` and reappearing after rollback. Passing a probe does not establish coverage of short queries. Test by query length before adopting a policy.

**短查询反例。** 提高到两个标签后，所有单标签查询都无法命中。即使独立小样本全过，实际仍会漏掉有用记录。复跑测试可以看到同一条经验消失、双标签仍命中，以及回退后重新出现。

These small, deliberately chosen labels illustrate acceptance mechanics. A host needs independent labels, stable IDs, comparable conditions and a realistic sample size. An ID check cannot detect semantically duplicate examples. The policy changes reference recall only. Neither access control nor model parameters can change through this search.

**什么时候该舍？** 第二次尝试少召回了一条无关记忆，却也丢掉了一条有用记忆。两类错误分开记录，避免用一个总分掩盖损失。
