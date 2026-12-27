# Shushu event protocol · v1 draft

[Schema](event.schema.json) · [Events](../samples/journey.jsonl) · [State transitions](../src/lib.rs) · [Trust model](../SECURITY.md)

**One stream per project and audience.** Each UTF-8 line is one JSON object and ends with LF. Route by authenticated context before opening a file. No role, timestamp, scope or identifier from model-generated text establishes authority. Never treat a replay as a request to execute the recorded action.

```json
{"id":"a1","at":1,"role":"human","action":{"type":"open","goal":"report","criterion":"signed-count","boundary":"no-names"}}
```

IDs are unique within the event stream. References use the ID of the relevant prior event. Use 1–64 characters from ASCII letters, digits, underscore, dash, colon, dot or U+4E00–U+9FFF. Do not put payloads, private information or credentials in IDs. Use one agreed clock unit. Unsigned times cannot decrease. The instant `until` is already expired. Use integers within the host's exact range.

## Transitions

| Action | Authority | Meaning |
| --- | --- | --- |
| `open` / `amend` | human | Record goal, criterion, boundary. The opening ID remains the task handle. An amendment creates a new revision, resets earlier projections and records a reason. |
| `pause` / `resume` | agent | Save checkpoint and next step against the current revision. Resume once against the exact pause event. |
| `submit` | agent | Submit an artifact handle for the active revision. |
| `inspect` | witness | Check a specific submission against the goal and system boundary. A failure requires rework. |
| `accept` / `cancel` | human | Accept only a current passing inspection. Cancel only while the agreement is open. |
| `grant` / `revoke` | human | Permit an exact effect after acceptance or withdraw it. A new permission supersedes its predecessor. |
| `reserve` | agent | Record one attempt against a specific current grant. An unknown result occupies the slot. |
| `settle` | witness | Supply a receipt after an attempt. A confirmed failure consumes the grant. Never encode an unknown outcome as failure. |
| `propose` | agent | Supply an opaque reference, kind, unique tags and expiry. A lesson references an acceptance. |
| `review` | human | Approve or reject a current candidate. |
| `sleep` / `wake` | human | Dormant ideas may be returned only with explicit opt-in, marked `lead_only`. They confer no permission. |
| `retire` / `correct` / `forget` | human | Retire a method, point to an approved replacement of the same kind, or clear a live projection. These transitions never purge a journal. |
| `fit` / `probe` | witness | Search tag thresholds 1–4 and score the selected one on separate labelled IDs. Each set needs both classes and 4–256 samples. |
| `adopt` / `revert` | human | Adopt a passing trial against the current policy generation or pop the active trial. Both invalidate pending proposals from earlier generations. |

See the schema for exact fields and [negative tests](../tests/protocol.rs) for illegal transitions. Reusing feedback IDs is rejected. The evaluator is responsible for genuinely distinct data and honest labels.

## Operator interface

```text
shushu demo
shushu policy
shushu replay JOURNAL [TRUSTED_HEAD]
shushu append JOURNAL EXPECTED_HEAD human|agent|witness < EVENT.json
shushu recall JOURNAL TRUSTED_HEAD NOW TAG,TAG [--ideas]
```

Use `root` on first append. An append returns `id` and the new `head`. Store this head outside the rollback domain. Replay without a head is diagnostic. A trusted host must compare with the current external pin before acting. Replay and recall do not send messages. Append errors use status 2 and a JSON error on stderr. An output or storage error may occur after a write. Reconcile before retry.

`sh scripts/continue.sh` exercises a fresh file, restarts between steps, then rejects a withdrawn grant and an older backup. The example supplies role assignments independently of the input. Do not grant model tools direct access to this interface.

## Conformance

The initial head is the literal UTF-8 string `root`. The next head is the lowercase hex SHA-256 of the bytes `shushu/v1`, one zero byte, the preceding ASCII head, one zero byte and the compact JSON serialization of the decoded event in Rust declaration order. Normalize absent optional acceptance to null. Preserve array order. No newline is hashed. Reordered input keys produce the same serialized event. This encoding is versioned, without a signature or trusted timestamp. The schema describes syntax, while the Rust state machine defines acceptance. The first reference journey ends at `243678e2da92994789b72e5dac144ce94f5686187341b7858dfa50644ba58c9e`.

Limits per journal are 50,000 events, 32 MiB total and 64 KiB per event excluding the final LF. A single append replays the preceding log, so total work across many appends can grow quadratically. This implementation targets bounded local sessions. It has no automatic retention, compaction, distributed lock or encryption. Never overwrite the only evidence to clear a size limit.

中文简述：同一项目和受众共享一条事件流，每次写入需要外部持有的最新凭据。提交人、核验人和接受人分别承担责任。记忆参考权与实际行动许可分开。旧备份与最新凭据不一致时应停下核对。详见[中文架构](../docs/zh/architecture.md)。

## Test an independent reader

Run `node protocol/check.mjs` with Node.js 20+ for a dependency-free encoding check. Run `cargo test --locked -p shushu --test vectors` to exercise the reference state machine.

* [The vectors](vectors.json) name three UTF-8 traces. Each starts at `root`. Compare your head after each line with the corresponding entry in `heads`. There are 41 checkpoints covering all 23 actions. The [amendment stream](../samples/amendments.jsonl) includes Chinese IDs and a proposal without the optional acceptance field.
* Each refusal is a separate branch. Apply exactly `prefix` lines, then attempt the supplied event via the supplied authenticated test role. Check the error and confirm that neither checkpoint nor state changed. Discard this branch before continuing. The 19 refusals include withdrawal, stale evidence, reusing labels and trying to adopt a failed trial.
* The [JavaScript reader](check.mjs) checks canonical encoding, including reordered input keys. It processes trusted fixtures and uses only exact JavaScript integers. It does not implement authorization, full JSON Schema validation or task execution. Use a lossless integer parser for the full unsigned 64-bit wire range. The [Rust tests](../tests/vectors.rs) check state transitions and the refusal branches.

独立实现可以逐行核对 41 个检查点。负例中的 `prefix` 是先成功读取的行数，每个负例都从指定位置独立开始。拒绝后，内容和检查点必须同时保持原样。示范中的 JavaScript 只检查编码，状态转移由 Rust 测试验证。
