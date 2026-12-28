# U 0.8 · 知行

[English](README.md) · [项目首页](../README.zh-CN.md) · [U 0.5](../u/) · [双版本样例](examples/今天的选择.u) · [网页演练](https://songshibo9151.github.io/shushu-harness/commitment.html?lang=zh&case=1111)

当一种计算办法变了，最初的判断还成立吗？为了回答这件事，我们写了两代 U。相同的承诺可以有不同的实现，最后用共同的输入和反例来核对。

| 入口 | U 0.5 · 可移植实验 | U 0.8.0 · 原生自举 |
| --- | --- | --- |
| 从哪里开始 | 仓库根目录的 Cargo 工作区 | 本目录的 `build.zsh` |
| 怎么运行 | Rust 实现，Linux 或 macOS | Apple 芯片 Mac，系统汇编接口与 U 原生工具 |
| 要读的源码 | [分别判断](../experiments/02-renewal/03-分别判断.u) | [今天的选择](examples/今天的选择.u) |
| 可以问什么 | 能找到哪条反例，修订能否迁移 | 能从哪些事实复用计算，证据不足时缺什么 |

两版语法不同。公开宿主仍用 U 0.5，原生版是独立的可选工具链。

## 不安装 U 也能试

在仓库根目录使用 Rust 1.90 或以上。

```sh
cargo run --locked -q -p ulang -- prove experiments/02-renewal/03-分别判断.u
cargo run --locked -q --example orchestrate -- --reference
```

第一条穷举 24 种情形。第二条输出 24 组判断，可以对照[保存的原生结果](../samples/u08-choices.txt)。0 表示否，1 表示是。第 20 例仍可提起旧灵感，已撤回的发布许可不能沿用。第 3 例恰好相反。新稿与旧素材相互独立是这条规则的前提。

## 从纯文本重建

需要 Apple 芯片 Mac、系统自带 zsh、Xcode Command Line Tools 和可用的 `/usr/bin/python3`。先审阅代码，只运行自己信任的本地程序。以下命令从仓库根目录开始。脚本要求输出目录尚不存在，生成物留在临时目录中。

```sh
work="$(mktemp -d)"
./u08/build.zsh "$work/U"
cd "$work/U"
./u 版本
./u 运行 examples/初见.u
./u 运行 examples/今天的选择.u
./u 验证
```

[起步解释器](bootstrap/seed.py)只负责两个受信任的 U 源文件。[系统接口](runtime/darwin.s)由系统汇编工具构建。[编译器](src/编译器.u)、[成器](src/成器.u)与[验谱](src/验谱.u)用 U 写成。第二代和第三代原生工具在同一台机器上逐字节比较。随后构建复用、共学等工具，共 32 个。签名是本地临时签名。主仓库不分发可执行文件、系统二进制接口或桌面应用。

如需在干净目录里重建、跑原生回归、再与 Rust 工作区现场比对，从仓库根目录运行 `sh scripts/check-u08.sh`。这条联合检查另需 Cargo。普通的 `sh scripts/check.sh` 只比对保存的结果。两版在这 24 个合成例子中的 48 项判断相同，不能由此推断任意程序等价或不同硬件上字节一致。

## 三条原则，三个实验

1. **一体反身**　写下[双确认规则](induction/problems/双确认.问)，给 `./创法` 一批合成输入，让它推导演算法，再用另一段程序核证。搜索空间由题目和实现限定。
2. **太极双升**　一次计算留下多少知识，关系到下一次能少读多少，也关系到现在多花多少。运行 `tools/知识演示.zsh`，看旧知识怎样回答第二问，又在哪个新问题上需要补问。
3. **知行合一**　运行 `./u 运行 examples/撤销与复用.u`。一次修改无法通过验收时，检查总量与有序结果能否一起恢复。再用 `tools/回声演示.zsh` 看两段历史交换顺序后为什么答案会变。

## 给 U 一条自己的规则

在刚生成的工具目录运行。这组输入跨过 80 和 90 两个分界。

```sh
trial="$(mktemp -d)"
printf '\120\121\133\110\144' > "$trial/input"
./创法 学习 induction/problems/双确认.问 "$trial/input" -o "$trial/method"
./创法 核证 induction/problems/双确认.问 "$trial/method"
```

[语言入门](language.md) · [看懂算法推导](docs/创造算法.md) · [知识复用](reuse.md) · [回到编排](../docs/zh/orchestration.md)

输入应来自你获准使用的来源。知识卷也可能包含敏感信息。工具只处理有限范围内的计算，标识可帮助发现内容变化，来源和权限仍由使用者核实。
