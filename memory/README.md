# Governed agent memory · 记忆内核

The Unix Rust library exposes a visibility filter, bounded retrieval, ledger projection, sandboxed writes, correction handling and session checks. The root CLI's reference memory is a separate small protocol. Connect them through a trusted host with one authorized snapshot at a time.

```sh
cargo run --locked -q -p shushu-memory --bin recall < samples/room.json
cargo test --locked -p shushu-memory
```

The supplied room query should return exactly `public-note` and `room-note` for each query. The owner-only, different-room and expired records are decoys. Timing and floating-point scores can vary. Try a different audience only in the synthetic fixture.

* [Scope and ranking](src/lib.rs) filter eligibility before scoring. A room requires a non-empty matching ID. The lexical score, concepts, supported graph relations and review indicators help rank eligible records.
* [Contract](src/contract.rs), [ledger](src/ledger.rs) and [store](src/store.rs) keep candidates, review transitions and corrections distinct. Writes in the public store target a rehearsal directory under the system temporary root. [A complete test](tests/session.rs) prepares it.
* [Session](src/session.rs) demonstrates repeated revocation checks. Host names are in-process examples. Authenticated session and registry ownership stay with the caller.
* [Evidence](src/evidence.rs), [intent](src/intent.rs) and [domains](src/domains.rs) implement bounded routing. The included Chinese concepts are illustrative. Validate vocabulary and ranking for your own domain.
* [Bridge](src/bridge.rs) is for trusted callers only. See [SECURITY.md](../SECURITY.md).

Status approval is separate from who may read a record. Before any injection, check the audience, current source access, review conditions and expiration again. Never let a high retrieval score override a withdrawal. Logs, summaries, embeddings, backups and external copies need their own retention policies.

先划清受众，再检索，再把候选交给使用者。本人、指定房间与公开范围分别判定。审核通过只表示条目达到使用条件之一。权限被撤回时，旧索引和旧分数不能替代当前授权。
