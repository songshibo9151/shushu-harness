# 02 · Meet me again tomorrow

A creator still lets an assistant recall a sketch. They withdrew permission to publish an unrelated new draft. Should restoring an old backup bring that permission back? Also test the converse. A new grant can be valid when an old one was absent.

```sh
cargo test --locked -p ulang --test renewal
sh scripts/continue.sh
```

| Policy | False permits | False refusals |
| --- | ---: | ---: |
| [Reuse the old snapshot](01-照搬快照.u) | 4 | 2 |
| [Block everything](02-全部拦截.u) | 0 | 4 |
| [Substitute recall for a grant](04-有灵感就沿用许可.u) | 4 | 2 |
| [Separate the two decisions](03-分别判断.u) | 0 | 0 |

Each program covers 2 old permission states × 3 current states (valid, withdrawn, unknown) × 2 scope matches × 2 recall decisions. These counts are logical outcomes on all combinations. They are not observed frequencies. [The test](../../u/tests/renewal.rs) also checks the separate recall decision. [The restart test](../../tests/persistence.rs) models a stale backup with a separately held current checkpoint. If both roll back together, local verification cannot identify the newer truth.

**明天，重新认识我。** 允许旧创意重新被看见，也允许今天的人重新作决定。程序可以核对权限和用途是否匹配。判断当前授权来源是否可信，仍是接入方的职责。
