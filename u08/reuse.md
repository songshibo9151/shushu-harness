# What can survive a computation? · 计算之后能留下什么？

[English overview](README.md) · [中文入口](README.zh-CN.md) · [完整语言手册](docs/语言.md)

The following exercises run inside the workspace produced by `build.zsh`. Each creates synthetic data in a temporary directory. 在新生成的工具目录里运行。演示使用临时目录中的合成数据。

| Command | What to check | 核对什么 |
| --- | --- | --- |
| `tools/知识演示.zsh` | A summary answers the alarm question. A parity question needs an extra bit. Reject a changed reply. | 旧知识能否回答是否报警？新问题缺少哪一位信息？修改补答后还能通过吗？ |
| `tools/回声演示.zsh` | The two halves have the same final answer in isolation. Their order changes the joint answer. | 两段单独都得到 0，左接右得到 1，右接左得到 0。 |
| `./u 验证` | Rebuild, reject a bad certificate and compare a derived answer with a direct replay. | 复查自举、拒绝坏证书，核对复用与重算。 |

## Try a third question · 再问一题

The two rules split the input at 80 and 90. The new question needs both boundaries. Each independent file starts a new history.

先学两条温度分界，再提一个需要两条分界的新问题。每份输入独立开始，不跨文件拼接窗口。

```sh
demo="$(mktemp -d)"
printf '\000\120\121\132\133\377\004\144' > "$demo/input"
./共学 留存 induction/problems/双确认.问 shared/越线.问 -- "$demo/input" -o "$demo/start"
pin="$(cat "$demo/start/标识.txt")"
./共学 借学 shared/突升.问 "$demo/start/经验.uh" "$pin" -o "$demo/result"
./共学 核借 shared/突升.问 "$demo/start/经验.uh" "$pin" "$demo/result"
```

For a counterexample, omit `shared/越线.问` when creating a new summary in a new directory. Borrowing should stop with exit 67 because the remaining categories lose a distinction required by the question. See the [repeatable check](tools/verify.zsh).

另建目录，留存时去掉第二条分界。借学会以状态码 67 停止。拿不出答案也可以是一条有用的结论。摘要与标识来自同一个演示目录，真实交接还需从独立可信来源核对标识、使用权限与来源。

| Tool | Purpose | 用途 |
| --- | --- | --- |
| `./u` | Compile, run, verify, retain and borrow | 编译、运行、核证、留存与补问 |
| `./创法` | Search for and check a method for one bounded problem | 推导并核对有限问题的计算方法 |
| `./知行` | Process batches, join ordered segments and check reuse | 分批续算、长忆接合与复核 |
| `./共学` | Retain shared categories for several related problems | 为多道相关题保留共同分类 |
| `./再算` | Prepare a trusted question once and compare later histories | 一次备题，换一份历史继续 |
