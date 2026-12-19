//! 白板离屏渲染（决策 #136 自 kz-app `pages/board` 下沉）：画布内容层绘制
//! （[`canvas`]）与导出 PNG 编排（[`export`]）。实机 GUI 页面与 HTTP 无头装配
//! （kz-api）调同一份实现——导出与屏显像素同源由单实现保证，双端出图必然一致。

pub mod canvas;
pub mod export;
