# Contributing · 一起复验

Start with a counterexample, a reproduction on another machine, a translation, or a small adapter that leaves control with the host. Chinese and English contributions are welcome.

1. Write the original commitment, what can change, what must stay true, and a test that would disprove your change.
2. Include a synthetic failure and a valid change that still works. Cover the adjacent boundary, such as another room, time, version or restored backup.
3. Run `sh scripts/check.sh --study` and `sh scripts/continue.sh`. Record the revision, OS, Rust version and any skipped checks. Keep failed rows and report all denominators.
4. Explain the rollback path. A schema change needs migration or an explicit version break, test vectors, and updated agent entry points.
5. Submit only material you may distribute under Apache-2.0. Keep personal details, real chats, business datasets, model credentials, corpora, screenshots, local paths and generated binaries outside the repository.

For changes to native U, run `sh scripts/check-u08.sh` on an Apple Silicon Mac. Report skipped platforms and keep the portable replay independent of installed U tools.

The protocol is a draft. A stability proposal should include interoperable readers, failures from independent hosts, and compatibility evidence. We welcome results that contradict a claim.

欢迎先交一个合成反例。写清目标、不可牺牲项、实现差异、外部证据、回退方式和复跑环境。尤其欢迎跨语言实现、独立复验与负面结果。涉及安全或隐私时请先读 [SECURITY.md](SECURITY.md)。
