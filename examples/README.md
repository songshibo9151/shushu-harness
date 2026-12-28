# One host, four components · 一次完整接入

[Three-role orchestration](../docs/en/orchestration.md) · [主责、执行与见证](../docs/zh/orchestration.md) · [Runnable example](orchestrate.rs)

[Source](host.rs) · [Host events](../samples/host.jsonl) · [Permitted rows](../samples/room.json) · [Expected output](../samples/host.expected.json)

```sh
cargo run --locked -q --example host
cargo test --locked --example host
```

A synthetic orchard team has accepted a report. It remembers a method for checking signatures and, when asked, can bring back an idea. Someone now wants to publish a separate draft. The reference host makes four decisions.

1. **Reconstruct the agreement.** Replay the original events in order with roles assigned outside the record. The example starts fresh for each branch. Events 14, 15 and 16 grant, withdraw and grant again. A live host needs a trusted current checkpoint stored separately.
2. **Retrieve within scope.** Intersect approved reference IDs with the [memory index](../memory/) at the requested time and audience. The sample maps opaque source IDs to synthetic content. A dormant idea requires explicit opt-in and remains a lead. Record access, reservation state and publishing rights have separate lifetimes.
3. **Interpret the current decision.** Run [the U rule](../experiments/02-renewal/03-分别判断.u) against the historical snapshot, a separate current decision, the draft’s scope and idea visibility. A stale feed is deliberately included. A valid policy result still has to match a live grant in the ledger.
4. **Check previous delivery.** Use the [native core](../native/) to classify an unresolved attempt. Only when the external decision, the past-delivery check and the exact journal grant agree can a local slot be reserved. There is no transport here.

| Independent branch | Expected result | Why |
| --- | --- | --- |
| `withdrawn` | `policy_stop` | The idea remains available. Publishing was revoked. |
| `unknown-grant` | `policy_stop` | An old snapshot cannot prove today's authority. |
| `stale-permission-feed` | `journal_stop` | The external feed disagrees with the recorded withdrawal. |
| `new-scope` | `policy_stop` | The grant is for another scope. |
| `unknown-delivery` | `reconcile` | A previous receipt is missing. A retry could send twice. |
| `expired-grant` | `journal_stop` | At the exact deadline the grant has already expired. |
| `fresh-grant-without-idea` | `reserved_locally` | A fresh grant can be valid with the old idea still asleep. |

**How to falsify this example.** Run the same search for a public audience and for another room. Neither may see the orchard-only idea. Move the clock to 200. The reference has expired even though the source data still exists. The tests exercise both cases. The example deliberately uses small immutable fixtures and a simulated clock. It does not establish current access for a real person, content ownership or delivery. Production invocation needs a new authorization check immediately before any real effect.

## 中文操作指南

先让果园小组验收报告，把有用的核对方法与一条暂时不用的灵感分开。接着尝试发布另一份新稿。把“今天的许可”改成撤回、未知、范围不符，或者给它一条和账本冲突的旧记录。最后试试上次送达未知、授权刚好到期，以及今天已经重新授权但没有唤醒灵感三种情况。

七条分支各自从指定时间点起步。前六条都会停下或等待核对。最后一条只在内存中占用一次执行机会，外发次数仍为零。样例中，检索按受众筛选，账本保留承诺和变更，U 分别判断参考与发布，调度内核处理重复执行。接入自己的系统时，需要另行提供登录身份、可信时间、最新授权、独立证据与实际执行端。
