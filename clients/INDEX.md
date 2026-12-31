# clients/ · 移动端壳工程落点（预留，暂无内容）

> 一句话用途：Android（Kotlin＋Gradle）与 iOS（Swift＋Xcode）原生壳的预留落点——开工时经 UniFFI 消费 kz-core/kz-store 等平台无关 crate；当前只有本说明。

## 结构图（本目录）

```
clients/
└── INDEX.md    本文件（当前唯一内容）
```

## 简要说明

- 桥接占位 crate kz-ffi 已删（决策 #130）；移动端开工时再立工程（绑定与骨架按当时选型生成，不提前占位；编译目标 `aarch64-linux-android`／`aarch64-apple-ios` 届时再装）。
- 平台无关纪律（决策 #130）：路径／时钟／随机数一律外部注入，文件访问走 kz-store trait；明细见 `../docs/tech.md`。
- 建工程时把 `build/`、`.gradle/`、`local.properties`、`DerivedData/`、`Pods/` 一并加进 `.gitignore`。
