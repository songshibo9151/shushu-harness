# How can three agents keep one promise?

[中文](../zh/orchestration.md) · [Interactive replay](https://songshibo9151.github.io/shushu-harness/commitment.html?case=1111&lang=en) · [Rust source](../../examples/orchestrate.rs) · [Full trace](../../samples/orchestration.json)

Yesterday an author agreed to publish. Today they withdrew permission. The old sketch remains available as inspiration. The new draft uses none of it. Give three roles two decisions to make, then let a person review those decisions. No publication takes place.

## Run four handoffs

From the repository root, use stable Rust 1.90 or later. Cargo may download locked dependencies on first build.

```sh
cargo run --locked -q --example orchestrate -- --case 1111
cargo run --locked -q --example orchestrate -- --case 0010 --accept
cargo run --locked -q --example orchestrate -- --case 1011 --raw
cargo run --locked -q --example orchestrate -- --no-witness
```

| Input | Observation | Ask the team |
| --- | --- | --- |
| `1111` | A stale yes becomes a false permit. Expect rework, pause, resume, resubmission and `verified`. | Why can we mention the sketch and still hold the draft? |
| `0010 --accept` | A stale no blocks a fresh grant. After repair the simulated human accepts. The lesson remains a `candidate`. | Why is the sketch off limits? |
| `1011 --raw` | Both decisions are correct, yet the simulated raw attachment fails the boundary check. | Can an accurate answer still cause harm? |
| `--no-witness` | No distinct reviewer. Expect exit 3 and empty stdout. | Who may revise the review arrangement? |

The four digits encode prior permission, current decision, scope match and permission to recall. The second digit means valid (0), withdrawn (1) or unknown (2). Other digits mean no (0) or yes (1). Unknown permission stops publication. The raw flag represents an attachment without reading any material. Acceptance is simulated. The example has no delivery adapter.

## Forward U · Give each role a bounded task

| Role | Receives | Returns |
| --- | --- | --- |
| Coordinator | The [covenant](../../samples/covenant.json), current goal, trusted record and available roles | Two questions, assignees, dependencies, handoff conditions and stop conditions |
| Producer | Draft permission and scope, separate permission to recall the sketch | A versioned pair of decisions. No raw content or self-approval |
| Witness | Current facts supplied by the host and the exact submission | A goal check, a boundary check and an evidence reference |
| Person | Current revision and review | Accept, refuse or revise. Any external action requires another grant |

The coordinator chooses available, capable and distinct producer and witness identities. Independent permissions can be examined in parallel. If the draft incorporates the sketch, add a dependency on rights to the material. That case falls outside this 24-row exercise.

For a workshop, hide the answer. Ask the producer first. Then let the witness read the original agreement directly, without relying on the producer’s explanation.

## Reverse U · Trace a bad result back to its cause

1. **Freeze the agreement.** A person opens the task. Keep the goal, criterion and boundary. The first submission deliberately trusts yesterday’s snapshot to make failures visible.
2. **Make two checks.** A separately written Rust witness checks the current decision and a raw-material flag. A coincidentally correct result offers little evidence for yesterday’s method.
3. **Return and resume.** If either check fails, retain the inspection, checkpoint and next action. On resume, recompute using [U 0.5](../../experiments/02-renewal/03-分别判断.u), remove the raw flag and inspect the new submission. A second failure stops the cycle for human review.
4. **Retain human choice.** Only the latest verified submission can be accepted. Simulated acceptance produces a candidate lesson. Adoption requires separate review. If the goal changes, prior submissions and checkpoints expire. See the [revision tests](../../tests/protocol.rs).

[Two U programs](../../u08/) cover all 24 combinations. The stale rule produces four false permits and two false refusals. Guarding against the first error can accidentally block new permission. Keep both counterexamples.

## Adapt one step to your host

One process simulates three jobs. The example roster names two workers. The coordinator and producer both use Agent authority in the journal. Separate labels alone cannot establish independence. A live host owns authentication, isolation of evidence, current authorization, actual dispatch and timeouts. Label a second prompt to the same model as self-review.

The run reads only the covenant ID, version, criterion and boundary identifier from the sample. The host implements the checks explicitly. Reading prose cannot grant permissions.

Start without side effects. Replace the producer with one local adapter and supply the witness with current facts from a separate source. Join by revision and submission. Replay `1111` and `0010`, then disconnect the witness. For persisted recovery run the [checkpoint exercise](../../scripts/continue.sh). See the [protocol](../../protocol/README.md) and [research limits](../zh/research/irp.md#L195-L201).
