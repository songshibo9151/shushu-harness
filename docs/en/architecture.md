# The lifecycle of a promise

[SOUL](soul.md) · [U language](../../u08/) · [Agent orchestration](orchestration.md) · [中文](../zh/architecture.md) · [Protocol](../../protocol/README.md) · [Research](research/README.md)

An agent writes a report. A witness confirms its evidence. A person accepts the result, then cancels printing. A week later the report is still a useful source. The old permission has expired. One success bit cannot represent all four facts.

```mermaid
flowchart TD
  H[Human brief] --> P[Versioned task]
  P --> S[Checkpoint and submit]
  S --> V{Goal and system evidence}
  V -->|failed| S
  V -->|passed| A[Human acceptance]
  A --> M[Propose lesson]
  M -->|review| R[Scoped recall]
  A --> G[Separate current grant]
  G -->|check effect and expiry| B[Reserve an attempt]
  B --> T[Independent receipt]
  R --> L[Labelled feedback]
  L --> F[Fit a candidate]
  F --> W[Probe on separate cases]
  W -->|human adopts| R
```

## Where each decision lives

| Layer | State and invariants | Implementation |
| --- | --- | --- |
| SOUL | Name a commitment, a failure condition and a witness. A value statement grants no permission. | [Public account](../../SOUL.md) · [Synthetic covenant](../../samples/covenant.json) |
| Orchestration | Assign distinct producer and witness identities. Route failed work for repair. Retain human acceptance. | [Runnable handoff](../../examples/orchestrate.rs) |
| Two U implementations | Check publication and recall on the same 24 synthetic inputs. The dialects differ. | [U 0.5](../../u/) · [U 0.8](../../u08/) |
| Commitment | An amendment invalidates the old submission and checkpoint. Accepted work is closed. A later goal needs a new brief. | [plan.rs](../../src/plan.rs) |
| Evidence | The witness binds checks to the submission. Both target quality and system boundaries must pass. A failed check requires a new submission. | [protocol tests](../../tests/protocol.rs) |
| Recoverability | Append one event against an independently remembered head. A stale writer, inconsistent tail or old backup presented against the current pin fails. | [journal.rs](../../src/journal.rs) |
| Reference memory | Review, time limits, dormancy, replacement, retirement and projection removal apply to opaque references. | [vault.rs](../../src/vault.rs) |
| Content retrieval | The separate memory crate ranks permitted records using lexical, concept and relation signals. The host supplies scope, current records and authorization. | [memory](../../memory/) |
| Learning | Search a small policy family, test on unused labelled IDs, require a strict improvement with no new error class increase, then wait for a human decision. | [learning.rs](../../src/learning.rs) |
| Execution | The ledger records a reservation and later evidence. A separate native core models queue selection and uncertain delivery. The examples have no live transport. | [native](../../native/) |
| U | A Chinese rule language separates intent, guards, work, evidence and checks. Its own search rules can change in response to failures. | [U](../../u/) |

[One host example](../../examples/README.md) composes these surfaces across seven branches. The root CLI does not silently open the memory crate's private store or instruct the native library to deliver anything.

## A host integration in five decisions

1. Authenticate outside the model. Select exactly one journal for the principal, audience and project. Use a separate host clock and an externally stored current head.
2. Have the human specify the goal, acceptable evidence, stop condition and non-negotiable boundary. Store private text in the host. Write opaque handles to the journal.
3. Let the agent submit a candidate. Have a separate witness inspect the artifact and a boundary such as another audience's access. Reconstruct the old expectation before reading the result.
4. At the moment of action, validate the current grant, signed-in identity, source access and exact destination. Record an attempt before calling a transport. Keep an unknown delivery pending until reconciled.
5. Preserve reviewed learning separately. Never use retrieval rank as permission. Retire failed rules. Track repair obligations independently from optional memories.

## Failure boundaries

For a crash during append, retain the file and trusted pin and stop the writer. Compare the intact prefix against an independent copy. Reconcile effects before creating a recovered journal. A truncated line must never be silently converted to success. If both the journal and pin were rolled back, the local verifier has no external clock of truth.

A judgement can be wrong even with a valid transcript. Check the source of the receipt and invite the affected person to challenge it. [Security assumptions](../../SECURITY.md)
