---
状态：🟢 完成（2026-12-17，PNG 导出 + DIY zip 导出/导入全链）
最后更新：2026-12-17
上游来源：T79 任务卡（M9）+ 旧库 diy.py export_zip L546-604 / import_zip L607-773 + diy.js exportPng L517-546 + 样机 11 左栏顶
---

# T79 · PNG 导出与 DIY zip

**门禁尾行**：`cargo nextest run --workspace --no-fail-fast` →
`Summary [295.412s] 537 tests run: 537 passed, 16 skipped`（全绿）；
`cargo clippy --workspace --all-targets` 0 error / 0 warning；`cargo fmt --check` 干净。

**结论**：PNG 导出（产品 84 尺寸半句）与 DIY zip 全链（产品 89）落码；zip 结构 schema 3
与旧版逐项同构（两处有意分歧见 §5 偏差 1/2），导入八步照旧版逐条，报告字段齐全。
取证 = kittest 真链路（17 条全绿，快照 4 张重建入库）+ kz-store 单测 8 条新链。

## 1. zip 结构逐项对照（旧版 export_zip vs 落码 `kz-store::diy_zip_export`）

| 条目 | 旧版 | 落码 | 验证 |
|---|---|---|---|
| manifest.json | schema_version=3/app/kind/count/created_at/templateCount | 同字段同序 | 单测断言 3/"diy"/1/1 |
| cards.json | 非软删卡全字段；剔除 data URL 三字段 | 同构（路径字段按码派生名回写，见偏差 1） | 往返单测 |
| templates.json | 预设全量（image 字段保留） | 同构（image=裸文件名回写，见偏差 2） | 往返单测 |
| nations.json | 11 国表（code/name/short/icon） | 旧表原样（中立 short=neutral） | 单测 11 行 + [3].short |
| keywords.json | 15 词条 | `DIY_KEYWORDS` | 单测 len=15 |
| README.md | 结构说明表 + 导入说明 | 文案照抄（卡数/预设数注入） | 条目存在断言 |
| images/ | 插画/缩略/种类/角标按文件名平铺 | 同构（缺文件跳过） | 往返落盘齐 |
| template-images/ | 预设图 | 同构 | 往返落盘齐 |
| icons/ | 包内卡用国 `{short}_k.png` | 同构；源=App icon_dir；neu→neutral 改名（偏差 3） | 单测 icons/sov_k.png |
| 压缩方式 | ZIP_DEFLATED | Stored（T40 零增量口径） | 偏差 4 |

## 2. 导入八步对照（旧版 import_zip L607-773 → `diy_zip_import`）

1. 校验：缺 cards.json 报错 / manifest 缺失按 schema 1 ✓（单测 `zip_import_file_failure_no_residue`）
2. 上限：500 卡 / 200 预设，超出记 skipped 不中断 ✓（`zip_import_limit_500`：500+1）
3. 查重改号：16 位大写码冲突 → next_code 改号 + mapping{旧:新} ✓（`zip_import_conflict_remaps_code` + kittest 冲突相）
4. schema 1/2 迁移：`convert_legacy_snapshot` 复用（revert 拍板口径：倍数→pct、overall→artHeight）✓（`zip_import_schema1_legacy_conversion`：2.0→100 / 150→2.5）
5. 图片：zip 读出 → 魔数校验 → 落 `用户数据_user/diy/`；缺失记 reasons 不中断 ✓
6. 预设：同 id 或同名同类型已存在 → 跳过去重；预设图落 templates/ ✓（`zip_import_template_dedupe`）
7. 整包事务：卡写入单事务全或无；失败回滚 + 清理已落盘孤儿图 ✓（落盘通道失败分支有测试；tx 内失败=纯 DB 错误走同清理）
8. 报告字段 imported/mapping/reasons/skipped/templatesImported/templateFailures/partial ✓

## 3. 报告字段表（`kz_store::diy::DiyImportReport`，旧版 API 同形）

| 字段 | 型 | 语义 |
|---|---|---|
| imported | usize | 成功入卡数 |
| mapping | BTreeMap | 旧码→新码（未改号也入表，旧版同口径） |
| reasons | BTreeMap | 改号原因 / 跳图原因（键=旧码） |
| skipped | Vec<DiySkipped{code,reason}> | 非法条目 / 超限 / 预设失败 |
| templates_imported / template_failures | usize | 预设成败计数 |
| partial | bool | skipped 非空（纯改号不算 partial，旧版同口径） |

## 4. 测试清单与产品 84/89 对齐

- kz-store 新增 8：structure_and_roundtrip（全字段等值/图片齐/mapping 空）、conflict_remaps、schema1、limit_500、file_failure_no_residue、template_dedupe、（原 45 条不动）。
- kittest 新增 2：`diy_png_export_chain`（钮在树→headless 吞 rfd→直调 begin_png_export→**1000×1404 断言**，产品 84）、`diy_zip_export_import_roundtrip_and_conflict`（UI 保存→store 导出→清库→**后台线程**导入→报告浮层→同包再导冲突改号，产品 89）。快照 4 张因左栏顶新块重建。
- UI：右栏「导出 PNG（1000×1404）」「打包 DIY zip」解禁（rfd 保存，默认名 `{卡名}_1000x1404_{yyyyMMddHHmmss}.png` / `DIY导出_{时间戳}.zip`，空名=「未命名」）；左栏顶「DIY 压缩包」小标题+导入/导出两枚边框钮（导出与右栏同函数）；导入后台线程（Store 随迁）+ 进度浮层 + 结果浮层（M6 三段样式：摘要/改号映射/跳过与原因）；成功 toast 摘要 + diy_packs 记录；卡牌库索引刷新钩子留 T80（`poll_diy_import` 注释锚）。
- 产品 84 前半句（四类出图）= T74-76 渲染链已验；导出与画布同帧同源（`last_rgba` 编码）。

## 5. 偏差清单

1. **cards.json 保留图路径字段**（任务书「剔除三路径字段」按旧版实读修正）：旧版剔除的是 data URL 三字段（image/typeImage/cornerImage），路径字段 imagePath 等旧版 cards.json 保留——是导入查图唯一线索；本版剔除 URL 字段（模型本就无）+ 按码派生名回写路径（现行 do_save 落盘不回填插画路径，导出侧兜底补齐）。thumb 同法回写。
2. **templates.json 保留 image 字段**（任务书「图路径字段剔除」同理修正，旧版 L616 同样保留；旧版读侧 basename 兼容裸名，双向兼容不受影响）。
3. **icons/ 中立图标补齐**：旧版 assets 无 neutral_k.png（导出静默跳过）；本版源 neu_k.png → zip 内命名 neutral_k.png（对齐 nations.json short 字段）。
4. **旧版 deflate 包不可读**（Stored-only，与 T51 卡组包同口径，读侧报「zip 文件非法」）；本仓包旧版 Python 可读。
5. **keep 判定收窄 ASCII 大写**（旧版 py `isalnum()` 会放行 16 位中文码——本版中文码自动改号，与 `is_client_code` 既有口径一致）。
6. **schema 换算以 revert 拍板口径为准**（任务书明示复用 convert_legacy_snapshot；旧版 import 对 schema 1 overall 直取倍数的分支不采用——150 pct → art_height 2.5）。
7. **预设上限超出记 skipped**（旧版静默丢弃；任务书「超出记入 skipped」）；预设去重加「同名同类型」（任务书；旧版仅同 id）。
8. **导入在途期用户库暂不可用**（Store 随后台线程迁出，进度浮层遮挡——Connection 单写者约束下的最小方案；实机挂账观察时长）。
9. **app.rs 最小接线（白名单外，T77b/T78 同款先例口径）**：PNG/zip 两条 rfd 通道 + 导入后台线程/回传轮询/进度浮层 + 三枚 requested_* 消费分支——页面只上报动作（页面不自持文件 IO 既有架构），共 5 处，均极薄。
