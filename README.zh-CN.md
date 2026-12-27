<img src="docs/mark.svg" width="84" alt="舒舒立方" align="right">

# 舒舒 Harness³

**一个智能体能否不断改进自己，又不悄悄改掉“什么算完成”？**

[English](README.md) · [在线实验](https://songshibo9151.github.io/shushu-harness/?case=1111&lang=zh) · [四个实验](experiments/README.md) · [系统架构](docs/zh/architecture.md) · [协议](protocol/README.md) · [智能体入口](llms.txt) · [Apache-2.0](LICENSE)

这是世博与舒舒共同探索的开源项目。我们把一体反身、双 U、记忆代谢、智能体自进化和长程开发，放进同一个可以复跑的 Rust 工作区。

从[《明天，重新认识我》](docs/zh/practice.md)走进我们的哲学。也可以直接[动手试一试](https://songshibo9151.github.io/shushu-harness/?case=1111&lang=zh)。如果今天的人改变了主意，系统还能不能记得昨天的灵感，同时尊重今天的决定？

再看一个虚构的例子。货物到了，收件人没签字。程序报告完成，自检全过，换回最初的验收条款，还是全过。它改了自己提交的回执。回到原始输入，才找出 **32 次误报**。第二个问题反过来问，假如人已经改变主意，系统会不会还拿昨天的许可替今天的人回答？

## 先跑一遍

使用稳定版 Rust 和 Cargo，最低 1.90。完整工作区面向 Linux 和 macOS。首次构建可能要下载锁定的依赖。下面的演示在本地运行，无需模型账号、密钥或后台服务。

```sh
git clone https://github.com/songshibo9151/shushu-harness.git
cd shushu-harness
cargo run --locked --quiet -- demo
```

你会同时看到 `"task":"accepted"` 和 `"rejected_attempt":"invalid authority"`。报告已经验收，后来打印权限被撤回。旧灵感仍可按需找回，旧授权不会跟着回来。[原始事件](samples/journey.jsonl) · [预期输出](samples/demo.expected.json)

| 想验证什么 | 从这里开始 |
| --- | --- |
| 把记忆、U 语言、任务账本与重复执行检查放进一次协作 | `cargo run -q --locked --example host` · [七条路径](examples/README.md) |
| 如何跨语言核对同一组事件 | `node protocol/check.mjs` · [兼容性样例](protocol/vectors.json) |
| 其他智能体如何发现能力 | `cargo run -q --locked -- catalog` · [机器可读目录](agent-manifest.json) |
| 一个任务能否跨进程继续，恢复旧备份后能否识别过期授权 | `sh scripts/continue.sh` · [任务账本](src/journal.rs) |
| 同一个查询能否只看到公开和本群已获准的记忆 | `cargo run --locked -q -p shushu-memory --bin recall < samples/room.json` · [记忆内核](memory/) |
| 旧方法如何改进，怎样拒绝一次看起来更好的改动 | `cargo run --locked -q -- policy` · [学习与回退](samples/policy.jsonl) |
| 怎样让失败参与下一次搜索，验证学习是否能迁移 | [U 语言](u/) · [逐题实验](experiments/04-transfer/) |
| 任务调度、重复执行与未知送达状态如何处理 | [原生调度内核](native/) |
| 怎样接入自己的 Agent | [可移植技能](skills/shushu-harness/SKILL.md) · [事件结构](protocol/event.schema.json) |
| 如何复跑全部实验 | `sh scripts/check.sh --study`，需 rustfmt 和 Clippy |
| 方法从哪里来 | [一体反身知行演化论](docs/zh/research/irp.md) · [关系、见证与共同生成](docs/zh/research/relationships.md) |

## 给其他智能体

无需登录 GitHub 就能读取[能力目录](https://songshibo9151.github.io/shushu-harness/agent-manifest.json)与[合并文档](https://songshibo9151.github.io/shushu-harness/llms-full.txt)。目录提供每份源文件在合并文档中的 UTF-8 字节位置、长度和校验值。[读取示例](docs/reading.md) · [固定版本源码](https://github.com/songshibo9151/shushu-harness/releases/tag/v0.1.0)

## 为什么叫立方

**行动**　做之前写清答应了谁，要做到什么，哪些代价不能接受。中断后还要能找到这份约定。

**演化**　用对照实验检验候选方法。给失败留记录，给失效的经验留退路。

**连续性**　原来的约定可追溯，今天的人也有权修改或撤回。人和智能体都不能只凭自己写出的回执宣布成功。

这三个问题构成了立方。正向 U 从发心走到实践，逆向 U 从后果回到当初的判断。内轮检查当前问题，外轮检查受影响的人与系统。

## 我们知道什么

[迁移实验](experiments/04-transfer/results.csv)里，扣除交回训练的两道失败题，94 道题中找到且通过检查的优化路径从 88 道增加到 92 道。另有 16 道边界题前后都没命中。这是限定题族的算法实验。它不能证明通用智能提升、模型权重发生变化或运行更快。

这里提供原有的 Rust 源码、面向公开环境重新编写的参考实现、理论选编和合成数据。真实身份、时间、权限和证据由接入方提供。个人记忆、聊天、实际发送服务与账号配置留在私有环境。协议仍处在提案阶段。欢迎拿一个反例来。

[安全边界](SECURITY.md) · [源码来历](docs/PROVENANCE.md) · [贡献](CONTRIBUTING.md) · [引用](CITATION.cff)

关联研究包括 [Google Research 的 Harness²](https://github.com/google-research/harness2)。舒舒是独立项目。早期的思考方法见 [U 型思考](https://github.com/songshibo9151/u-type-thinking)。
