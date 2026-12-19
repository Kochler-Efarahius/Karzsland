# clients/（移动端壳工程，预留占位）

一句话用途：Android（Kotlin + Gradle）与 iOS（Swift + Xcode）原生壳工程，通过 kz-ffi（UniFFI 生成绑定）消费 kz-core / kz-store；移动端开工时创建工程，现在只有本说明，不放任何工程文件。

## 结构

```text
clients/
├── 安卓_android/   Android 壳工程（Kotlin + Gradle）预留占位
└── 苹果_ios/       iOS 壳工程（Swift + Xcode）预留占位
```

## 简要说明

- **谁写**：移动端阶段创建工程时建立；现在只有本说明，不放任何工程文件。
- **AI 何时读**：移动端开工时，配合 kz-ffi 的绑定说明。
- **首次内容来源**：UniFFI 生成的 Kotlin / Swift 绑定 + Gradle / Xcode 工程骨架。
- **平台编译目标**（移动端开工时再安装，现在不装）：
  - Android：`aarch64-linux-android` 等 + cargo-ndk
  - iOS：`aarch64-apple-ios`

### 平台无关纪律（摘自 crates/kz-ffi/src/lib.rs 文件头）

> 平台无关纪律（从 kz-core 起就要守住，这是移动端能复用的前提）：
> 路径 / 时钟 / 随机数一律由外部注入，不直接调用平台 API，
> 文件系统访问全部走 kz-store 的 trait，而不是散落的 std::fs。

### 构建产物不入库（已在 `.gitignore`）

- Android：`build/`、`.gradle/`、`local.properties` 等。
- iOS：`DerivedData/`、`Pods/` 等。
