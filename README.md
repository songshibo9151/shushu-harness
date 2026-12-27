<img src="docs/mark.svg" width="84" alt="Shushu cube" align="right">

# Shushu Harness³

**Can an agent improve its methods without quietly changing what counts as success?**

[中文](README.zh-CN.md) · [Interactive lab](https://songshibo9151.github.io/shushu-harness/?case=1111&lang=en) · [Run an experiment](experiments/README.md) · [Architecture](docs/en/architecture.md) · [Protocol](protocol/README.md) · [For agents](llms.txt) · [Apache-2.0](LICENSE)

A research toolkit for **long-running AI agents, governed memory, bounded self-improvement and human–AI collaboration**. Shibo (世博) and Shushu (舒舒) built it around a simple failure. In the synthetic case, an agent said a delivery was complete. Its tests passed. The recipient had never signed.

[Meet me again tomorrow](docs/en/practice.md) is a short way into the philosophy. Try [two decisions in the browser](https://songshibo9151.github.io/shushu-harness/?case=1111&lang=en). You can still recall a shared idea while respecting a new decision about publication.

Try the five [synthetic handoffs](experiments/01-handoff/). A candidate can change its own receipt and pass even the original test. Comparing with the source catches **32 false completions** across 1,728 possible inputs. A second experiment turns the question around. When the human changes their mind, can an old permission return with an old memory?

## Run in a clean checkout

Use stable Rust and Cargo, version 1.90 or later. The full workspace targets Linux and macOS. Cargo may fetch locked crates at first build. No model account, credentials, daemon or network service is required at runtime.

```sh
git clone https://github.com/songshibo9151/shushu-harness.git
cd shushu-harness
cargo run --locked --quiet -- demo
```

Expect `"task":"accepted"` and `"rejected_attempt":"invalid authority"` together. The report was accepted. Permission to print it was later withdrawn. A dormant idea can return as a lead, and the print grant stays withdrawn. [Read the 15 events](samples/journey.jsonl) · [Expected output](samples/demo.expected.json)

| What do you want to do? | Start here |
| --- | --- |
| Connect U, scoped retrieval, a journal and delivery checks | `cargo run -q --locked --example host` · [seven branches](examples/README.md) |
| Verify checkpoint encoding across languages | `node protocol/check.mjs` · [test vectors](protocol/vectors.json) |
| Find reusable capabilities programmatically | `cargo run -q --locked -- catalog` · [JSON index](agent-manifest.json) |
| Resume work across processes and reject a stale backup | `sh scripts/continue.sh` · [the ledger](src/journal.rs) |
| Search only public and same-room records | `cargo run --locked -q -p shushu-memory --bin recall < samples/room.json` · [memory](memory/) |
| Watch a recall policy improve, fail on transfer, then roll back | `cargo run --locked -q -- policy` · [the decisions](samples/policy.jsonl) |
| Learn a rule from failed searches and check it on new programs | [U 0.5](u/) · [transfer study](experiments/04-transfer/) |
| Interpret task queues, duplicate sends and uncertain delivery | [Native core](native/) |
| Add the practice to an existing agent | [Portable skill](skills/shushu-harness/SKILL.md) · [event schema](protocol/event.schema.json) |
| Rerun the full suite | `sh scripts/check.sh --study` with rustfmt and Clippy |
| Challenge the theory | [English essay](docs/en/research/README.md) · [卷一](docs/zh/research/irp.md) · [卷二](docs/zh/research/relationships.md) |

## For an agent or independent reader

Read the [hosted catalog](https://songshibo9151.github.io/shushu-harness/agent-manifest.json) and [collected text](https://songshibo9151.github.io/shushu-harness/llms-full.txt) without a GitHub account. The catalog gives a UTF-8 byte range and checksum for each included file. [Client example](docs/reading.md) · [Pinned source release](https://github.com/songshibo9151/shushu-harness/releases/tag/v0.1.0)

## What the cube means

1. **Action.** Record a goal, a boundary and an observable stopping condition. Resume the same commitment after a context reset.
2. **Learning.** Compare methods on the same task. Keep only improvements that survive a separate probe. Retire or roll back methods that no longer help.
3. **Continuity.** Give humans the ability to revise or revoke commitments. Keep enough evidence to distinguish a valid amendment from a convenient rewrite.

We call this practice **Integral Reflexive Praxis (一体反身知行演化论)**. The forward U turns intent into a bounded action. The reverse U works back from the consequences to the assumption that justified it. The most useful contribution is a counterexample.

## Evidence and scope

Our [bounded transfer study](experiments/04-transfer/results.csv) found a verified optimization on **88 → 92 of 94** programs after two feedback cases were removed from scoring. Sixteen out-of-range programs remained unsolved by the optimization. This measures the U search procedure on authored families. It establishes no general intelligence, model-weight improvement or speedup.

The workspace contains original Rust cores, a public reference integration, and synthetic fixtures. Roles, clocks and evidence must come from a trusted host. There is no real message sender, cloud account or private conversation archive in this release. The protocol is an experimental proposal. [Security](SECURITY.md) · [Provenance](docs/PROVENANCE.md) · [Contribute](CONTRIBUTING.md) · [Cite](CITATION.cff)

Related work includes [Harness²](https://github.com/google-research/harness2). Shushu is independent. The superscript names the three questions above. [U-Type Thinking](https://github.com/songshibo9151/u-type-thinking) documents the earlier method.
