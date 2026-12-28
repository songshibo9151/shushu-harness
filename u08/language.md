# A small U 0.8 program · 读懂第一段 U

[完整中文语言手册](docs/语言.md) · [Build](README.md) · [从源码重建](README.zh-CN.md)

The program below is part of [Today’s choices](examples/今天的选择.u). Change the input to 1 to model a withdrawal or to 2 to model an unknown decision. Both should print 0. Only an explicit current grant (0) in the requested scope (1) prints 1.

把以下内容放在生成好的工具目录中，保存为 `first.u`，运行 `./u 运行 first.u`。把第一个实参改成 1（撤回）或 2（未知），输出会从 1 变成 0。

```u
一体 发布判断

术 可发(现行, 同范围) {
    归 现行 == 0 && 同范围 == 1
}

术 主() {
    印(可发(0, 1))
    归 0
}
```

| U | English | 中文 |
| --- | --- | --- |
| 一体 | Name the program | 为程序命名 |
| 术、归 | Define a function and return an integer | 定义函数、返回整数 |
| 知、变 | Bind a value or a mutable variable | 声明值或变量 |
| 当、若、否 | Loop or choose a branch | 循环或分支 |
| 观、判 | Derive an observation and test a threshold | 从输入派生观察量并判断阈值 |
| 律、谱 | Describe state transitions and compose ordered segments | 定义状态变化，保留历史的有序作用 |
| 行、验、原 | Make a tentative change, check it and reference the prior value | 尝试更新、核验、引用原值 |

U 0.8 uses signed 64-bit integer values, fixed-size byte arrays and explicit control flow. A nonzero value means true. The [rollback example](examples/撤销与复用.u) shows a transaction that restores two derived observations. This does not undo external effects.

U 0.5 has a separate [rule grammar](../u/README.md). Its `发心` field explains intent to a human reader. The executable conditions, output and checks carry the testable part of that intent.

两版示例要交给各自的工具执行。`行` 与 `验` 可以约束程序内的改动，已经发生的外部影响仍要另行修复。
