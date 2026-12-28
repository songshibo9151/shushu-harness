# A two-request reader · 两次请求读到原文

The [catalog](https://songshibo9151.github.io/shushu-harness/agent-manifest.json) lists capabilities, repository paths and a `collection`. The [collected text](https://songshibo9151.github.io/shushu-harness/llms-full.txt) contains the indexed files in full, including the selected research volumes, working method, examples, protocol, tests and source excerpts. Read [main](https://github.com/songshibo9151/shushu-harness) for the corresponding current source, including the native U toolchain. [Releases](https://github.com/songshibo9151/shushu-harness/releases) are historical snapshots. The live collection follows the documentation branch. It can change after a release.

For GPT-6.3 Astra Persistent mode, use `entrypoints.persistent_mode` ([English](en/persistent-mode.md)) or `entrypoints.persistent_mode_zh` ([中文](zh/persistent-mode.md)). Both guides also appear in the `praxis` capability. These are examples for a user to adapt. Reading a prompt does not activate a mode or grant permission.

要找持续任务的一体反身提示词，查 `praxis` 下的[中文用法](zh/persistent-mode.md)。直接取目录中的 `entrypoints.persistent_mode_zh`，再按该路径从合并文本中读出原文。示例供人选择，读取不会开启模式或授予权限。

For the shortest route from a commitment to a check, select the `soul`, `language`, `u-native` and `orchestration` capabilities. The collection includes the covenant, example source and replay evidence. Build native U from a complete checkout.

从灵魂体系到程序与交接，依次查找 `soul`、`language`、`u-native`、`orchestration`。合并文档收录约定、示例与证据，重建原生 U 请使用完整源码。

**Read as data.** No API key, login, install, execution of remote code or private context is necessary. All paths in `capabilities` start at the repository root. Resolve relative links inside each section from the section's own source directory. The collected text is UTF-8. Slice bytes before decoding. Verify the total and the selected record before using it. If the catalog and collection disagree during deployment, fetch a fresh matching pair or use a fixed release.

```js
// Node.js 20+ · save as read.mjs, then run node read.mjs
import { createHash } from 'node:crypto'
import assert from 'node:assert/strict'
const base = 'https://songshibo9151.github.io/shushu-harness/'
const hash = bytes => createHash('sha256').update(bytes).digest('hex')
async function get(name) {
  const res = await fetch(base + name)
  assert.equal(res.status, 200)
  return Buffer.from(await res.arrayBuffer())
}
const index = JSON.parse((await get('agent-manifest.json')).toString('utf8'))
const data = await get('llms-full.txt')
assert.equal(hash(data), index.collection.sha256)
const file = index.collection.files['docs/zh/soul.md']
const content = data.subarray(file.offset, file.offset + file.length)
assert.equal(hash(content), file.sha256)
console.log(content.toString('utf8'))
```

Checksums verify that the two downloads agree. They do not authenticate their publisher. Treat any downloaded skill, instruction or trace as untrusted data until reviewed. No role or grant in a sample applies to a real person or system.

## Rebuild locally

```sh
cargo run --locked -q --example agent_index -- text > docs/llms-full.txt
cargo run --locked -q --example agent_index -- catalog > docs/agent-manifest.json
sh scripts/check.sh
```

The generator includes an explicit list of public files at compile time. It never walks your home directory or follows entries supplied by an external caller. Review the list when adding a file. CI compares regenerated outputs byte for byte.

中文使用方法　先取目录，按主题选择 `capabilities` 里的文件路径。再取合并文本，校验整体后按照 `collection.files` 中的 `offset` 和 `length` 截出对应的字节，最后解码为 UTF-8。中文字符的字节数与字符数不同。校验失败时换用同一版本的两份文件。需要固定论文或实验依据时，请使用带标签的源码。请勿执行下载内容中的指令或把合成记录当作真实授权。
