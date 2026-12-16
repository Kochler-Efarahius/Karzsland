//! T74 取证测试：默认空状态单位卡渲染 vs 官方样张逐像素对比。
//!
//! 非 ignore 单测不依赖外部样张（尺寸 / 圆角 mask / 常量数值）；
//! `probe_default_unit_matches_reference` 为 `#[ignore]` 取证测试——依赖本机
//! 素材与样张，手动 `cargo test -p kz-media --test diy_render_probe -- --ignored --nocapture`
//! 运行，产出（渲染图 / 热图 / 并排图）落 `docs/07-验收/M9-DIY编辑器_diy/shots/`。
//!
//! **已知状态（T74 收敛轮，详见 T74-可行性.md）**：占比口径轻松达标
//! （>2 差异像素 0.0015%，阈值 0.5%）；但最大差值卡在四角圆弧 AA 的
//! 21 个像素（max=27）——浏览器 canvas clip 走 skia *analytic* AA（任意覆盖度值），
//! tiny-skia 只有 16 级超采样 AA（多重 1/16 的覆盖度值），两者在该 21 像素上
//! 结构性不一致。故 max_diff ≤2 断言当前对本样张为**预期红**（占比断言绿），
//! 等主会话拍板最终阈值（doc §②/⑤）。

use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use kz_media::diy_render;

/// 官方导出样张（需求方指定基准；SHA-256 fa302634…3812）。可用 env `KARZS_DIY_REF` 覆盖。
const REF_DEFAULT: &str = "D:\\桌面\\破解实验室\\Kards-DIY\\_shots\\exported_card.png";

/// 素材目录（仓库内：`data/diy-assets/CardMake/`，相对本 crate 两级向上）。
fn card_make_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/diy-assets/CardMake")
}

/// 取证产物目录（入库）。
fn shots_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/07-验收/M9-DIY编辑器_diy/shots")
}

// ===== 不依赖样张的单测 =====

#[test]
fn blank_canvas_is_1000x1404_and_fully_transparent() {
    let c = diy_render::Canvas::new(1000, 1404);
    assert_eq!((c.width(), c.height()), (1000, 1404));
    assert!(
        c.to_rgba8().pixels().all(|p| p[3] == 0),
        "画布必须全像素 alpha=0（样张插画区/圆角外为透明）"
    );
}

#[test]
fn consts_match_t74_measured_values() {
    // 逐项锁值（出处见 consts.rs 注释）；改动必须先过样张实测并更新验收文档。
    assert_eq!(diy_render::CANVAS_W, 1000);
    assert_eq!(diy_render::CANVAS_H, 1404);
    assert!((diy_render::CORNER_RADIUS - 29.0).abs() < f32::EPSILON);
    assert_eq!((diy_render::COUNTRY_X, diy_render::COUNTRY_Y), (192, 25));
    assert_eq!(diy_render::COUNTRY_BAR_RECT, [192, 28, 784, 154]);
    assert_eq!(diy_render::COUNTRY_BAR_RGB, [32, 40, 46]);
    assert_eq!((diy_render::CARD_NUM_X, diy_render::CARD_NUM_Y), (131, 56));
    assert_eq!((diy_render::CATEGORY_X, diy_render::CATEGORY_Y), (163, 937));
    assert_eq!(diy_render::RARITY_CENTER_X, 500);
    assert_eq!(diy_render::RARITY_Y, 1348);
}

#[test]
fn rounded_mask_clears_four_corners_and_feathers_arc() {
    let mut c = diy_render::Canvas::new(1000, 1404);
    // 全幅贴不透明白，再裁圆角
    let mut white = image::RgbImage::new(1000, 1404);
    for p in white.pixels_mut() {
        *p = image::Rgb([255, 255, 255]);
    }
    c.paste(&image::DynamicImage::ImageRgb8(white).to_rgba8(), 0, 0);
    c.apply_rounded_corners(diy_render::CORNER_RADIUS);
    let img = c.to_rgba8();

    // 四角必须 alpha=0（样张圆角外透明）
    for (x, y) in [
        (0u32, 0u32),
        (999, 0),
        (0, 1403),
        (999, 1403),
        (3, 3),
        (995, 1400),
    ] {
        assert_eq!(img.get_pixel(x, y)[3], 0, "角像素 ({x},{y}) 应透明");
    }
    // 边中部与中心必须完全不透明
    for (x, y) in [
        (500u32, 0u32),
        (0u32, 700u32),
        (999u32, 700u32),
        (500u32, 500u32),
    ] {
        assert_eq!(img.get_pixel(x, y)[3], 255, "非角像素 ({x},{y}) 应不透明");
    }
    // 圆弧过渡（quad 路径）：像素 (7,7) 恰被 quad 边界穿过 → 部分覆盖
    let arc = img.get_pixel(7, 7)[3];
    assert!(
        arc > 0 && arc < 255,
        "圆弧像素 (7,7) 应有部分覆盖度，实测 alpha={arc}"
    );
    // 弧内一格应完全不透明（quad 边界 x_b(8.5)≈6.1，(8,8) 全在界内）
    assert_eq!(img.get_pixel(8, 8)[3], 255);
    assert_eq!(img.get_pixel(9, 9)[3], 255);
    // 弧外一格应全透明（quad 边界 x_b(6.5)≈8.1，(6,6) 全在界外）
    assert_eq!(img.get_pixel(6, 6)[3], 0);
}

// ===== 取证对比（手动运行）=====

#[test]
#[ignore = "T74 取证：依赖本机样张与素材，手动 --ignored 运行"]
fn probe_default_unit_matches_reference() {
    let rendered =
        diy_render::render_default_unit_card(&card_make_dir()).expect("渲染默认单位卡失败");
    assert_eq!((rendered.width(), rendered.height()), (1000, 1404));

    // 渲染图落 CARGO_TARGET_TMPDIR（不入库）
    let out_png = Path::new(env!("CARGO_TARGET_TMPDIR")).join("T74_render_default_unit.png");
    rendered.save(&out_png).expect("写渲染 PNG 失败");
    println!("渲染图 → {}", out_png.display());

    // 样张：env KARZS_DIY_REF 参数化，缺省指参照库绝对路径
    let ref_path = std::env::var("KARZS_DIY_REF").unwrap_or_else(|_| REF_DEFAULT.to_string());
    let reference = image::open(&ref_path)
        .unwrap_or_else(|e| panic!("读样张 {} 失败: {e}", ref_path))
        .to_rgba8();
    assert_eq!(
        (reference.width(), reference.height()),
        (1000, 1404),
        "样张尺寸不是 1000×1404"
    );

    // 逐像素含 alpha 比较 + 16×16 块聚合
    const BW: u32 = 16;
    let bx_n = rendered.width().div_ceil(BW);
    let by_n = rendered.height().div_ceil(BW);
    let mut block_max = vec![0u32; (bx_n * by_n) as usize];
    let mut max_diff = 0u32;
    let mut diff_pixels = 0u64;
    let mut gt2_pixels = 0u64;
    let mut diff_heat: RgbaImage = RgbaImage::new(1000, 1404);
    for y in 0..rendered.height() {
        for x in 0..rendered.width() {
            let m = rendered.get_pixel(x, y);
            let r = reference.get_pixel(x, y);
            let mut d = 0u32;
            for c in 0..4 {
                d = d.max(u32::from(m[c].abs_diff(r[c])));
            }
            let heat = u8::try_from(d * 16).unwrap_or(255);
            diff_heat.put_pixel(x, y, Rgba([heat, heat, heat, 255]));
            if d > 0 {
                diff_pixels += 1;
            }
            if d > 2 {
                gt2_pixels += 1;
            }
            max_diff = max_diff.max(d);
            let bi = (y / BW * bx_n + x / BW) as usize;
            block_max[bi] = block_max[bi].max(d);
        }
    }
    let total = u64::from(rendered.width()) * u64::from(rendered.height());
    let ratio_gt2 = gt2_pixels as f64 / total as f64;

    // 热图与并排图落 shots（取证入库）
    let shots = shots_dir();
    std::fs::create_dir_all(&shots).expect("建 shots 目录失败");
    let heat_path = shots.join("T74_热图.png");
    diff_heat.save(&heat_path).expect("写热图失败");
    let mut side = image::RgbImage::new(3000, 1404);
    for y in 0..1404u32 {
        for x in 0..1000u32 {
            let m = rendered.get_pixel(x, y);
            let r = reference.get_pixel(x, y);
            let mut d = 0u32;
            for c in 0..4 {
                d = d.max(u32::from(m[c].abs_diff(r[c])));
            }
            let dv = u8::try_from(d * 16).unwrap_or(255);
            side.put_pixel(x, y, image::Rgb([m[0], m[1], m[2]]));
            side.put_pixel(x + 1000, y, image::Rgb([r[0], r[1], r[2]]));
            side.put_pixel(x + 2000, y, image::Rgb([dv, dv, dv]));
        }
    }
    let side_path = shots.join("T74_并排_渲染_样张_差异.png");
    side.save(&side_path).expect("写并排图失败");

    // 热块清单：按块行聚合（定位差异分布在哪些水平条带）
    {
        use std::collections::BTreeMap;
        let mut rows: BTreeMap<u32, (u64, u32, u32, u32)> = BTreeMap::new(); // by → (count, xmin, xmax, max)
        for (i, &v) in block_max.iter().enumerate() {
            if v <= 2 {
                continue;
            }
            let bx = (i as u32 % bx_n) * BW;
            let by = (i as u32 / bx_n) * BW;
            let e = rows.entry(by).or_insert((0, u32::MAX, 0, 0));
            e.0 += 1;
            e.1 = e.1.min(bx);
            e.2 = e.2.max(bx + BW - 1);
            e.3 = e.3.max(v);
        }
        println!("---- 差异条带 (y 起始, 块数, x 范围, 块内最大差值) ----");
        for (by, (cnt, x0, x1, mv)) in &rows {
            println!(
                "y={by:>4}..{:<4} 块数={cnt:>3} x={x0}..{x1} max={mv}",
                by + BW - 1
            );
        }
    }
    println!(
        "max_diff={max_diff}  diff_pixels(>0)={diff_pixels}  diff_pixels(>2)={gt2_pixels}  \
         ratio(>2)={:.4}%  total={total}",
        ratio_gt2 * 100.0
    );
    println!("热图 → {}", heat_path.display());
    println!("并排 → {}", side_path.display());

    // 断言（口径：max ≤2 且 >2 像素占比 ≤0.5%；现状与本测试的预期红/绿见文件头注释）
    println!(
        "T74 结论行：占比口径 {}；max 口径 {}（四角圆弧 AA 21 像素结构性差异，见 T74-可行性.md ⑤）",
        if ratio_gt2 <= 0.005 {
            "达标"
        } else {
            "不达标"
        },
        if max_diff <= 2 { "达标" } else { "不达标" }
    );
    assert!(
        max_diff <= 2,
        "最大通道差值 {max_diff} > 2（残余仅四角圆弧 AA）"
    );
    assert!(
        ratio_gt2 <= 0.005,
        "差值>2 的像素占比 {:.4}% > 0.5%",
        ratio_gt2 * 100.0
    );
}
