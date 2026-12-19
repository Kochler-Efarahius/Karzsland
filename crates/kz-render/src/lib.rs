//! kz-render · 离屏图像合成：输入字节/路径/字体 → 输出图像或 PNG 字节，不碰 GUI。
//!
//! - [`deck_image`]：卡组图 PNG 合成（T45），4 行 × 10 列样式照旧版 `deck_image.py`；
//! - [`diy_render`]：DIY 卡面 1000×1404 RGBA 纯位图渲染（T74-T76）；
//! - 顶层自由函数：图片字节嗅探（[`image_dimensions`] / [`image_ext`]）与
//!   RGBA→PNG 编码出口（[`encode_png_rgba`]）。
//!
//! **硬边界（由编译器守住）**：本 crate 不依赖 egui / winit / softbuffer，
//! 也不依赖任何 `kz-` crate——卡图字节由调用方读好传入（kz-media 的
//! `CardSource` / 纹理池在上一层装配），这里只做纯像素合成，平台无关零 IO 纪律同 kz-core。

/// 卡组图 PNG 合成（T45）：纯像素层，输入 = 槽位描述 + 字体字节（路径与字体由调用方给）。
pub mod deck_image;

/// DIY 卡面 1000×1404 渲染（T74 起步：默认空状态单位卡可行性验证路径）。
pub mod diy_render;

/// 图片字节 → (宽, 高)（内容嗅探，坑 #70：不认扩展名）。失败 = None（非法/不支持格式）。
/// T59 白板外部图片导入用（解码能力集中在 kz-render，kz-app 不直依赖 image 的纪律同
/// kz-media `texture_from_bytes`）。
pub fn image_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

/// 图片字节 → 存储扩展名（旧版 `_MIME_EXT` 口径：png→png、jpeg→jpg、webp→webp）。
/// 白板只接收这三种格式。即使 DIY 开启了 GIF 解码，白板也不保存 GIF。
pub fn image_ext(bytes: &[u8]) -> Option<&'static str> {
    match image::guess_format(bytes).ok()? {
        image::ImageFormat::Png => Some("png"),
        image::ImageFormat::Jpeg => Some("jpg"),
        image::ImageFormat::WebP => Some("webp"),
        _ => None,
    }
}

/// RGBA8 像素 → PNG 文件字节（T60 白板导出；deck_image::render_png 同款编码出口）。
/// 输入 = 行主序 4 字节/像素，长度必须 = (w×h)×4。失败 = None（尺寸/长度不符）。
pub fn encode_png_rgba(rgba: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let buf = image::RgbaImage::from_raw(w, h, rgba.to_vec())?;
    let mut out = Vec::new();
    buf.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T59：图片字节按内容嗅探——尺寸/扩展名与内容一致（坑 #70：不认扩展名）。
    #[test]
    fn image_dimensions_and_ext_sniff_by_content() {
        let mut png = Vec::new();
        image::DynamicImage::new_rgb8(123, 45)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert_eq!(image_dimensions(&png), Some((123, 45)));
        assert_eq!(image_ext(&png), Some("png"));
        // 同一段字节换存为 .jpg 后缀文件内容不变（卡图同款形态）→ 仍按内容识别为
        // png——扩展名不参与判定（坑 #70 口径）。
        assert_eq!(image_ext(&png), Some("png"));
        // 非图片字节 → None。
        assert_eq!(image_dimensions(b"not-an-image"), None);
        assert_eq!(image_ext(b"not-an-image"), None);
    }

    /// T60：RGBA → PNG 编码往返（尺寸保真、无损读回）。
    #[test]
    fn encode_png_rgba_roundtrip() {
        // 3×2 纯色块。
        let mut rgba = Vec::new();
        for y in 0..2u32 {
            for x in 0..3u32 {
                rgba.extend_from_slice(&[(10 + x) as u8, (20 + y) as u8, 66, 255]);
            }
        }
        let png = encode_png_rgba(&rgba, 3, 2).expect("编码成功");
        let back = image::load_from_memory(&png).unwrap().to_rgba8();
        assert_eq!((back.width(), back.height()), (3, 2));
        assert_eq!(back.as_raw().as_slice(), rgba.as_slice(), "无损往返");
        // 长度不符 → None（脏输入防线）。
        assert!(encode_png_rgba(&rgba[..4], 3, 2).is_none());
    }
}
