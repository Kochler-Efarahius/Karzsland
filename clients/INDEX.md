# clients/ · 移动端壳工程落点（预留，暂无内容）

> 一句话用途：Android（Kotlin + Gradle）与 iOS（Swift + Xcode）原生壳工程的预留落点——移动端开工时通过 UniFFI 生成绑定，消费 kz-core / kz-store 等平台无关 crate；当前仓库没有任何桥接 crate 与客户端代码，本目录只有本说明。

## 结构图（本目录）

```text
clients/
└── INDEX.md    本文件（当前唯一内容；安卓 / iOS 工程目录开工时创建）
```

## 简要说明

- **现状**：原预留的桥接占位 crate kz-ffi 已随仓库重构删除（决策 #130，crate 基础项，收尾批落档）；移动端仍是预留方向，桥接 crate 等 v2 开工时再立（工程骨架与绑定按当时选型生成，不提前占位）。
- **谁写**：移动端阶段创建工程时建立；此前不放任何工程文件。
- **AI 何时读**：移动端开工时，配合 UniFFI 绑定说明与各库的平台无关纪律（docs/tech/architecture.md）。
- **首次内容来源**：UniFFI 生成的 Kotlin / Swift 绑定 + Gradle / Xcode 工程骨架。
- **平台编译目标**（移动端开工时再安装，现在不装）：Android `aarch64-linux-android` 等 + cargo-ndk；iOS `aarch64-apple-ios`。

### 平台无关纪律（移动端能复用的前提，决策 #130）

> 路径 / 时钟 / 随机数一律由外部注入，不直接调用平台 API；
> 文件系统访问全部走 kz-store 的 trait，而不是散落的 std::fs。

从 kz-core 起就要守住；纪律明细见 docs/tech/tech-design.md §3 与 docs/tech/architecture.md。

### 构建产物不入库

Android（`build/`、`.gradle/`、`local.properties`）与 iOS（`DerivedData/`、`Pods/`）的忽略规则，在工程目录创建时一并加进 `.gitignore`（旧目录名的失效规则已于 2026-12-20 重构批清理）。
