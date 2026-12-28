# Trust boundary

This is a local research harness. Keep the checkout, journal directory, Cargo toolchain, U inputs and adapters under trusted control. Use isolated synthetic projects for examples. There is no hosted service or bundled identity provider.

* A host authenticates people, agents and witnesses and derives their roles. A string such as `human` or `owner_verified` represents that decision. Never expose the CLI, JSON bridge, local files, FFI or receipt flags to an untrusted peer as authorization endpoints.
* Keep an independent current checkpoint. A full restore including the checkpoint can defeat rollback detection. Single-host advisory locks require cooperating writers on a local filesystem. Reconcile storage after an ambiguous write. The kernel provides no distributed consensus or exactly-once network transport.
* Never execute unreviewed U programs, generated code or native plugins in a privileged context. Limit CPU, memory and input sizes. On Unix use a private directory and mode 0600 files. The Rust FFI is for trusted native callers. See each safety contract in source.
* Keep raw private text out of the journal, including freeform tags and names. Treat reference IDs and derived data as sensitive. The reference forget transition removes an active projection. It does not erase historical log bytes, backups or the source material. Design retention and erasure separately in your host.
* A witness must obtain real observations outside the candidate. Never turn an unknown delivery into a retry just to close a task.

For a sensitive problem, use GitHub's private reporting option if shown, or request a private contact channel through a neutral issue without reproduction details. Do not include private data, credentials, production logs or exploit details in a public issue.

角色、时间、证据和当前权限都由可信宿主提供。不要把本地命令直接开放给不受信任的请求。历史日志、来源和备份各自需要独立的删除策略。请勿公开真实记录或敏感复现细节。

## Native U 0.8 · 原生 U

Only build reviewed sources. The bootstrap interpreter handles two fixed files and the native programs execute local machine code. They have no sandbox. Use a clean build directory, synthetic inputs and separately verified records. The example roster simulates distinct roles. A real host must authenticate the current decision and witness independently.

起步解释器只用于仓库内两份已审阅的源码。原生工具会实际运行本机程序，请勿执行不可信的源码或题目。样例没有真实账号或发送接口。保留的知识卷也需要授权和隔离。
