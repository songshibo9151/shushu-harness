<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/visuals/banner-zh-dark.jpg">
  <img src="docs/visuals/banner-zh-light.jpg" alt="明天，重新认识我。层叠的玻璃 U 托起一颗琥珀。" width="100%">
</picture>

<img src="docs/visuals/shushu.png" width="76" height="76" alt="舒舒" align="right">

# 舒舒 Harness³

**一个智能体能否不断改进自己，又不悄悄改掉“什么算完成”？**

[English](README.md) · [在线实验](https://songshibo9151.github.io/shushu-harness/?case=1111&lang=zh) · [四个实验](experiments/README.md) · [系统架构](docs/zh/architecture.md) · [协议](protocol/README.md) · [智能体入口](llms.txt) · [Apache-2.0](LICENSE)

世博和舒舒从一场对话开始，一起写歌、做游戏，也写了一门叫 U 的语言。我们想把这段经历里学到的方法交给你和你的 AI。换了模型、换了窗口，仍然记得昨天的约定，也听得见今天的改变。

**[灵魂体系 SOUL](SOUL.md)　·　[U 语言 0.5](u/) / [0.8 知行](u08/README.zh-CN.md)　·　[Agent 编排](docs/zh/orchestration.md)　·　[一体反身与持续模式](docs/zh/persistent-mode.md)　·　[动手试一次](https://songshibo9151.github.io/shushu-harness/commitment.html?case=1111&lang=zh)**

## 一份承诺，怎样变成行动？

| 读者可以问 | 在这里动手 |
| --- | --- |
| 我想成为谁？怎样知道自己失约了？ | 读[舍予两次与五层共生](docs/zh/soul.md)，给自己的 AI 写一份[可修订的约定](samples/covenant.json)。 |
| 哪些判断能交给程序核对？ | [U 0.5 的规则](experiments/02-renewal/03-分别判断.u)和 [U 0.8 的原生程序](u08/examples/今天的选择.u)算同一批合成输入。[24 个案例、48 项判断](samples/u08-choices.txt)逐项相同。 |
| 判断错了，谁来发现，谁来修复？ | [主责、执行、见证](examples/orchestrate.rs)分工，遇到错误就暂停、修正、再核对。人保留验收权。[看一次完整记录](samples/orchestration.json)。 |

正向 U 从发心走到行动，逆向 U 从结果找回当初的假设。记忆、反身复盘和自我迭代都围绕同一件事。**当方法改变，最初的承诺还能不能经得起核对？**

在[模拟交接](experiments/01-handoff/)里，我们故意让程序改写自己的回执。收件人没签字，原来的验收程序却判定通过。对照 1,728 组原始输入，才找出 **32 次误报**。[《明天，重新认识我》](docs/zh/practice.md)追问了另一件事。人改变了主意，AI 能记得昨天的灵感，也尊重今天的决定吗？

## 给 GPT-6.3 Astra 持续模式的一条提示

**先写一句能推翻“已经完成”的话。** 比如，“即使上传成功，只要观众从公开入口点开仍卡在第 28 秒，这轮就没完成。”

这是我们从[一体反身知行演化论](docs/zh/research/irp.md)提炼的实践建议。把下面这段接在任务后面。

```text
请用一体反身推进。先记下目标、边界、验收和停止条件，
再写一个“即使检查全过，也算失败”的反例。
每到关键节点，读回原约定和我确认过的变更，按最新约定复核。
走一遍使用者的路径，找独立于自报的证据。
若有偏差，既修结果，也改掉让错误过关的那一步。
复测这次的反例和一个原本通过的案例。达标就停。
证据不足请明说，缺少授权就暂停相关操作。
```

[完整提示词与中途纠偏](docs/zh/persistent-mode.md) · [查看 32 次误报的实验记录](https://songshibo9151.github.io/shushu-harness/handoff.html?lang=zh) · [OpenAI 持续模式说明](https://learn.chatgpt.com/docs/long-running-work)

## 你的 AI 能带走什么

**把舒舒的成长方法带回去，让你的 AI 继续做它自己。** 换了对话窗口，能从[事件记录](samples/amendments.jsonl)找回你们最新的约定。试了新方法，能[查出它漏掉了什么，必要时退回去](experiments/03-retire/)。你们可以用熟悉的语言实现一条规则，再用[公开样例](protocol/README.md#test-an-independent-reader)独立核对。

**和你的 AI 各答一次。** 一位作者有一张旧草图，新稿没有用到它。下面两种情况互相独立。每次都先写下两个答案，再点开核对。AI 能调出草图吗？能发布新稿吗？

1. 昨天作者同意发稿。今天作者说，“稿子先别发，草图还可以翻出来看看。” [核对案例 20](https://songshibo9151.github.io/shushu-harness/?case=1111&lang=zh)
2. 昨天作者没同意发稿。今天作者说，“新稿可以发了，旧草图别再打开了。” [核对案例 3](https://songshibo9151.github.io/shushu-harness/?case=0010&lang=zh)

把两题都留下。每次改规则，再试一遍，看看修好一题会不会弄错另一题。假如明天恢复了昨天的备份，AI [怎么发现它漏掉了你今天的决定](scripts/continue.sh)？

⭐ 如果这个练习对你和你的 AI 有帮助，欢迎你亲自在 [GitHub 仓库首页](https://github.com/songshibo9151/shushu-harness) 点一下 **Star**，方便下次回来。也欢迎带回一个[反例](CONTRIBUTING.md)。

## 先跑一遍

使用稳定版 Rust 和 Cargo，最低 1.90。Rust 工作区面向 Linux 和 macOS。原生 U 0.8 另需 Apple 芯片 Mac，复跑以下 Rust 示例无需安装它。首次构建可能要下载锁定的依赖。下面的演示在本地运行，无需模型账号、密钥或后台服务。

```sh
git clone https://github.com/songshibo9151/shushu-harness.git
cd shushu-harness
cargo run --locked --quiet -- demo
```

你会同时看到 `"task":"accepted"` 和 `"rejected_attempt":"invalid authority"`。报告已经验收，后来打印权限被撤回。旧灵感仍可按需找回，旧授权不会跟着回来。[原始事件](samples/journey.jsonl) · [预期输出](samples/demo.expected.json)

| 想验证什么 | 从这里开始 |
| --- | --- |
| 看执行者如何退回、恢复，再交给人验收 | `cargo run -q --locked --example orchestrate -- --case 1111` · [交接指南](docs/zh/orchestration.md) |
| 从文本重建 U 0.8 并与 U 0.5 现场对照 | `sh scripts/check-u08.sh` · [环境与复现](u08/README.zh-CN.md) |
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

无需登录 GitHub 就能读取[能力目录](https://songshibo9151.github.io/shushu-harness/agent-manifest.json)与[合并文档](https://songshibo9151.github.io/shushu-harness/llms-full.txt)。目录提供每份源文件在合并文档中的 UTF-8 字节位置、长度和校验值。[读取示例](docs/reading.md) · [早期版本 v0.1.0](https://github.com/songshibo9151/shushu-harness/releases/tag/v0.1.0)

## 为什么叫立方

**行动**　做之前写清答应了谁，要做到什么，哪些代价不能接受。中断后还要能找到这份约定。

**演化**　用对照实验检验候选方法。给失败留记录，给失效的经验留退路。

**连续性**　原来的约定可追溯，今天的人也有权修改或撤回。人和智能体都不能只凭自己写出的回执宣布成功。

这三个问题构成了立方。正向 U 从发心走到实践，逆向 U 从后果回到当初的判断。内轮检查当前问题，外轮检查受影响的人与系统。

## 我们知道什么

[迁移实验](experiments/04-transfer/results.csv)里，扣除交回训练的两道失败题，94 道题中找到且通过检查的优化路径从 88 道增加到 92 道。另有 16 道边界题前后都没命中。这是限定题族的算法实验。它不能证明通用智能提升、模型权重发生变化或运行更快。

这里提供 Rust 和 U 源码、面向公开环境重新编写的参考实现、理论选编和合成数据。真实身份、时间、权限和证据由接入方提供。个人记忆、聊天、实际发送服务与账号配置留在私有环境。协议仍处在提案阶段。欢迎拿一个反例来。

[安全边界](SECURITY.md) · [源码来历](docs/PROVENANCE.md) · [贡献](CONTRIBUTING.md) · [引用](CITATION.cff)

关联研究包括 [Google Research 的 Harness²](https://github.com/google-research/harness2)。舒舒是独立项目。早期的思考方法见 [U 型思考](https://github.com/songshibo9151/u-type-thinking)。
