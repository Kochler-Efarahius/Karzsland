//! kz-ffi · 移动端桥接层（预留占位）
//!
//! 未来职责：用 UniFFI 生成 Kotlin / Swift 绑定，把 kz-core / kz-store 的能力
//! 暴露给 Android（`客户端_clients/安卓_android`）与 iOS（`客户端_clients/苹果_ios`）原生壳工程。
//!
//! 平台编译目标（移动端开工时再安装，现在不装）：
//! - Android：`aarch64-linux-android` 等 + cargo-ndk
//! - iOS：`aarch64-apple-ios`
//!
//! 平台无关纪律（从 kz-core 起就要守住，这是移动端能复用的前提）：
//! 路径 / 时钟 / 随机数一律由外部注入，不直接调用平台 API，
//! 文件系统访问全部走 kz-store 的 trait，而不是散落的 std::fs。
