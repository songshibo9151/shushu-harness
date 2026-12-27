# Native task core · 原生调度内核

This Unix Rust crate comes from Shushu's local scheduling and handoff runtime. It contains no account configuration or transport. The caller supplies authorized file descriptors, a stable revision, scope and factual observations.

| File | Responsibility |
| --- | --- |
| [transition.rs](src/transition.rs) | Select an eligible job, recover bounded attempts, reserve or block repeated sends, settle observed outcomes |
| [history.rs](src/history.rs) | Read bounded regular files without changing the caller's cursor |
| [scope.rs](src/scope.rs) | Select records within a matching scope and check file revisions |
| [lib.rs](src/lib.rs) | Versioned in-process ABI. Review its safety contract before calling it |

`cargo test --locked -p shushu-harness` runs synthetic checks. Treat an unavailable or uncertain receipt as a state requiring reconciliation. Never expose the FFI as an untrusted service. An open file descriptor is a capability.

任务队列、并发互斥和重复执行保护可以独立复测。这里不打开真实聊天、不连接设备，也不提供消息发送器。
