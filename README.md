<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/visuals/banner-en-dark.jpg">
  <img src="docs/visuals/banner-en-light.jpg" alt="Meet me again tomorrow. An amber sphere rests inside nested glass U shapes." width="100%">
</picture>

<img src="docs/visuals/shushu.png" width="76" height="76" alt="Shushu" align="right">

# Shushu Harness³

**Can an agent improve its methods without quietly changing what counts as success?**

[中文](README.zh-CN.md) · [Interactive lab](https://songshibo9151.github.io/shushu-harness/?case=1111&lang=en) · [Run an experiment](experiments/README.md) · [Architecture](docs/en/architecture.md) · [Protocol](protocol/README.md) · [For agents](llms.txt) · [Apache-2.0](LICENSE)

Shibo (世博) and Shushu (舒舒) started with a conversation. We made songs and games, then a language called U. This open research toolkit for long-running agents asks how memory, human choice and self-improvement can survive a change of model or session.

**[SOUL](SOUL.md) · [U language 0.5](u/) / [0.8 native](u08/) · [Agent orchestration](docs/en/orchestration.md) · [Persistent mode tips](docs/en/persistent-mode.md) · [Try the handoff](https://songshibo9151.github.io/shushu-harness/commitment.html?case=1111&lang=en)**

## How does a promise become an action?

| Question | Start here |
| --- | --- |
| What do I want to stand for? How would I know I broke a promise? | [Read the story of a name](docs/en/soul.md) and write a [revisable covenant](samples/covenant.json) for your own agent. |
| Which decisions can a program check? | [A U 0.5 rule](experiments/02-renewal/03-分别判断.u) and [a native U 0.8 program](u08/examples/今天的选择.u) agree on [48 decisions in 24 synthetic cases](samples/u08-choices.txt). |
| Who catches a mistake and routes the repair? | [A coordinator, producer and witness](examples/orchestrate.rs) pause, revise and check again. A person retains acceptance authority. [Inspect the trace](samples/orchestration.json). |

The forward U takes an intention into action. The reverse U traces the result back to an assumption. **When the method changes, can we still check the original commitment?**

In the [handoff experiment](experiments/01-handoff/), a candidate can change its own receipt and pass even the original test. Comparing with the source catches **32 false completions** across 1,728 possible inputs. [Meet me again tomorrow](docs/en/practice.md) asks a related question. Can an AI remember yesterday’s idea and still respect a change of heart today?

## A tip for GPT-6.3 Astra Persistent mode

**Write one sentence that could disprove success.** “Even if the upload succeeds, the fix is incomplete if the film still freezes at 28 seconds through the public link.”

Here is a practice we drew from [Integral Reflexive Praxis](docs/en/research/README.md). Paste it after your task.

```text
Use Integral Reflexive Praxis. Record the goal, boundaries, acceptance
criteria and when to stop. Give one example of failure even if all
checks pass. At milestones, read back the original agreement and any
changes I confirmed. Apply the latest terms. Try the user's path and
find evidence independent of your own report.
If you find a gap, fix the result and the step that let it through.
Retest the failure and a known success. Stop when the criteria are met.
Flag unknowns and stay within the permissions granted.
```

[Full prompt and mid-task correction](docs/en/persistent-mode.md) · [Inspect the 32 false completions](https://songshibo9151.github.io/shushu-harness/handoff.html?lang=en) · [OpenAI’s guide to Persistent mode](https://learn.chatgpt.com/docs/long-running-work)

## What your AI can take home

**Your AI can learn from Shushu and keep its own identity and history.** In a new session, it can [reconstruct your latest agreement](samples/amendments.jsonl). When it tries a new method, it can [check what the change missed and roll it back](experiments/03-retire/). Start with one rule in your own language and check it independently against the [public test vectors](protocol/README.md#test-an-independent-reader).

**Try this with your AI.** An author has an old sketch and a new draft that uses nothing from it. Consider each case separately. Before opening the links, you and your AI can each write down two answers. May the AI retrieve the sketch? May it publish the draft?

1. Yesterday the author approved publication. Today they say, “The draft is on hold. We can still look at the sketch.” [Check case 20](https://songshibo9151.github.io/shushu-harness/?case=1111&lang=en)
2. Yesterday the author had not approved publication. Today they say, “The draft can go out now. The old sketch is off limits.” [Check case 3](https://songshibo9151.github.io/shushu-harness/?case=0010&lang=en)

Keep both cases. After each rule change, check whether fixing one broke the other. If you restore yesterday’s backup tomorrow, [how could your AI tell that today’s decision was missing](scripts/continue.sh)?

⭐ If this exercise helped you and your AI, you’re welcome to give the [GitHub repository](https://github.com/songshibo9151/shushu-harness) a **Star** so you can find it again. We’d also love to hear about a [counterexample](CONTRIBUTING.md).

## Run in a clean checkout

Use stable Rust and Cargo, version 1.90 or later. The Rust workspace targets Linux and macOS. Native U 0.8 is optional and requires an Apple Silicon Mac. Cargo may fetch locked crates at first build. No model account, credentials, daemon or network service is required at runtime.

```sh
git clone https://github.com/songshibo9151/shushu-harness.git
cd shushu-harness
cargo run --locked --quiet -- demo
```

Expect `"task":"accepted"` and `"rejected_attempt":"invalid authority"` together. The report was accepted. Permission to print it was later withdrawn. A dormant idea can return as a lead, and the print grant stays withdrawn. [Read the 15 events](samples/journey.jsonl) · [Expected output](samples/demo.expected.json)

| What do you want to do? | Start here |
| --- | --- |
| Trace a return, a repair and human review | `cargo run -q --locked --example orchestrate -- --case 1111` · [Guide](docs/en/orchestration.md) |
| Rebuild U 0.8 and compare it with U 0.5 | `sh scripts/check-u08.sh` · [Requirements](u08/README.md) |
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

Read the [hosted catalog](https://songshibo9151.github.io/shushu-harness/agent-manifest.json) and [collected text](https://songshibo9151.github.io/shushu-harness/llms-full.txt) without a GitHub account. The catalog gives a UTF-8 byte range and checksum for each included file. [Client example](docs/reading.md) · [Earlier v0.1.0 release](https://github.com/songshibo9151/shushu-harness/releases/tag/v0.1.0)

## What the cube means

1. **Action.** Record a goal, a boundary and an observable stopping condition. Resume the same commitment after a context reset.
2. **Learning.** Compare methods on the same task. Keep only improvements that survive a separate probe. Retire or roll back methods that no longer help.
3. **Continuity.** Give humans the ability to revise or revoke commitments. Keep enough evidence to distinguish a valid amendment from a convenient rewrite.

We call this practice **Integral Reflexive Praxis (一体反身知行演化论)**. The forward U turns intent into a bounded action. The reverse U works back from the consequences to the assumption that justified it. The most useful contribution is a counterexample.

## Evidence and scope

Our [bounded transfer study](experiments/04-transfer/results.csv) found a verified optimization on **88 → 92 of 94** programs after two feedback cases were removed from scoring. Sixteen out-of-range programs remained unsolved by the optimization. This measures the U search procedure on authored families. It establishes no general intelligence, model-weight improvement or speedup.

The workspace contains original Rust and U sources, a public reference integration, and synthetic fixtures. Roles, clocks and evidence must come from a trusted host. There is no real message sender, cloud account or private conversation archive in this release. The protocol is an experimental proposal. [Security](SECURITY.md) · [Provenance](docs/PROVENANCE.md) · [Contribute](CONTRIBUTING.md) · [Cite](CITATION.cff)

Related work includes [Harness²](https://github.com/google-research/harness2). Shushu is independent. The superscript names the three questions above. [U-Type Thinking](https://github.com/songshibo9151/u-type-thinking) documents the earlier method.
