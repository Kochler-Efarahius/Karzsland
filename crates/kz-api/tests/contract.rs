//! T06 契约测试（axum 测试客户端 = tower oneshot）：真实 1745 卡语料直打 Router，
//! 断言响应形状 + 计数基线 + 筛选/排序/分页语义。错误体口径见模块 doc。
//! T32 第二册（卡组 / 设置）：每个用例一份临时用户库，直打同一种 Router。

use axum::{body::Body, http::Request, http::StatusCode};
use kz_api::{load_data, router, ApiState};
use kz_core::{Nation, Rarity};
use serde_json::Value;
use tower::ServiceExt;

fn state() -> ApiState {
    // 仓库旁 data/（kz-app data_root 同布局；CI/本机一致）。
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data");
    load_data(&dir).expect("契约测试数据加载失败")
}

/// 共享单线程测试运行时（oneshot / to_bytes 都是 Future）。
fn rt() -> &'static tokio::runtime::Runtime {
    static RT: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("测试运行时")
    })
}

/// 原始响应（状态 + 字节）——HTML/静态页用，不解析 JSON。
fn get_raw(router: &axum::Router, uri: &str) -> (StatusCode, axum::body::Bytes) {
    let res = rt().block_on(async {
        router
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .body(Body::empty())
                    .expect("请求构造"),
            )
            .await
            .expect("oneshot")
    });
    let status = res.status();
    let body = rt()
        .block_on(async { axum::body::to_bytes(res.into_body(), 32 * 1024 * 1024).await })
        .expect("响应体读取");
    (status, body)
}

fn get(router: &axum::Router, uri: &str) -> (StatusCode, Value) {
    let (status, body) = get_raw(router, uri);
    (
        status,
        serde_json::from_slice(&body).expect("响应 JSON 解析"),
    )
}

fn get_list(router: &axum::Router, query: &str) -> Value {
    let (status, body) = get(router, &format!("/api/v1/cards{query}"));
    assert_eq!(status, StatusCode::OK, "列表请求失败：{query} → {body}");
    body
}

#[test]
fn health_ok() {
    let r = router(state());
    let (status, body) = get(&r, "/api/v1/health");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
}

#[test]
fn meta_counts_baseline() {
    let r = router(state());
    let (status, body) = get(&r, "/api/v1/meta");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["counts"]["cards"], 1745);
    assert_eq!(body["counts"]["relations"], 403);
    assert_eq!(body["counts"]["buildable"], 1612);
    assert!(body["official_version"].as_str().is_some());
    assert!(body["hq_defaults"].as_object().is_some());
}

#[test]
fn stats_shapes() {
    let r = router(state());
    let (status, body) = get(&r, "/api/v1/stats");
    assert_eq!(status, StatusCode::OK);
    for key in ["by_nation", "by_rarity", "by_pool", "by_cost_bucket"] {
        let m = body[key].as_object().expect(key);
        assert!(!m.is_empty(), "{key} 空");
        let sum: usize = m.values().filter_map(|v| v.as_u64()).sum::<u64>() as usize;
        assert!(sum >= 1745, "{key} 合计 {sum} < 总卡数（按桶覆盖面）");
    }
}

#[test]
fn cards_search_t34() {
    let r = router(state());
    // T-34 前缀匹配卡名族（T-34 76k 1940 / T-34 85k 1944 / T-34-76k…）。
    let body = get_list(&r, "?search=T-34");
    let total = body["total"].as_u64().expect("total");
    assert!(total > 0 && total < 200, "T-34 total = {total} 不合理");
    for item in body["items"].as_array().expect("items") {
        let hit = ["name", "english", "text_flat"].iter().any(|k| {
            item[*k]
                .as_str()
                .is_some_and(|s| s.to_lowercase().contains("t-34"))
        });
        assert!(hit, "命中卡不含 T-34：{}", item["id"]);
    }
}

#[test]
fn cards_dims_compose_nation_rarity() {
    let r = router(state());
    // 两组条件叠加（product-spec 17 口径）：苏联 + 金卡。
    let body = get_list(&r, "?nations=苏联&rarities=金卡&limit=1000");
    let items = body["items"].as_array().expect("items");
    assert!(!items.is_empty());
    assert_eq!(body["total"].as_u64().unwrap(), items.len() as u64);
    for item in items {
        assert_eq!(item["nation"], "苏联");
        assert_eq!(item["rarity"], "金卡");
    }
}

#[test]
fn cards_invert_excludes_group() {
    let r = router(state());
    let body = get_list(&r, "?nations=苏联&invert=1&limit=1000");
    assert!(body["items"]
        .as_array()
        .expect("items")
        .iter()
        .all(|i| i["nation"] != "苏联"));
    assert!(body["total"].as_u64().unwrap() > 1000); // 全库大头
}

#[test]
fn cards_sort_and_pagination() {
    let r = router(state());
    let p1 = get_list(&r, "?sort=cost&limit=10&offset=0");
    let p2 = get_list(&r, "?sort=cost&limit=10&offset=10");
    let a = p1["items"].as_array().expect("p1");
    let b = p2["items"].as_array().expect("p2");
    assert_eq!(a.len(), 10);
    assert_ne!(a[0]["id"], b[0]["id"], "offset=10 与首页重叠");
    // 费用升序（费用桶序；None 排位由 kz-core sort_hits 定，只验首尾不倒挂）。
    let cost = |v: &Value| v["cost"].as_u64().unwrap_or(u64::MAX);
    assert!(cost(&a[0]) <= cost(&a[a.len() - 1]));
    // total 分页前后一致。
    assert_eq!(p1["total"], p2["total"]);
}

#[test]
fn cards_unknown_param_value_is_400_unified_body() {
    let r = router(state());
    let (status, body) = get(&r, "/api/v1/cards?nations=火星");
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    assert!(body["error"]["message"].as_str().is_some());
}

#[test]
fn card_detail_with_relations_resolved() {
    let r = router(state());
    // 从关系表任取一条边，两端都应能解析出对方。
    let st = state();
    let edge = &st.data.relations[0];
    let (status, body) = get(&r, &format!("/api/v1/cards/{}", edge.source));
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["card"]["id"], edge.source.as_str());
    let rels = body["relations"].as_array().expect("relations");
    assert!(!rels.is_empty(), "有关系边的卡详情 relations 空");
    for rel in rels {
        assert!(rel["card"]["id"].is_string(), "关系卡未解析：{rel}");
        assert!(rel["direction"] == "来源" || rel["direction"] == "去向");
    }
}

#[test]
fn card_detail_404_unified_body() {
    let r = router(state());
    let (status, body) = get(&r, "/api/v1/cards/不存在_id");
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");
}

#[test]
fn random_n_distinct_buildable() {
    let r = router(state());
    let body = get_list(&r, ""); // 占位避免格式抖动
    assert!(body["total"].as_u64().unwrap() >= 1612);
    let (status, body) = get(&r, "/api/v1/cards/random?n=10");
    assert_eq!(status, StatusCode::OK);
    let items = body["items"].as_array().expect("items");
    assert_eq!(items.len(), 10);
    let ids: Vec<_> = items
        .iter()
        .map(|i| i["id"].as_str().expect("id"))
        .collect();
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    assert_eq!(ids.len(), unique.len(), "随机结果重复：{ids:?}");
    assert!(items.iter().all(|i| i["buildable"] == true));
}

#[test]
fn openapi_and_swagger_served() {
    let r = router(state());
    let (s1, doc) = get(&r, "/api/v1/openapi.json");
    assert_eq!(s1, StatusCode::OK);
    assert_eq!(
        doc["openapi"].as_str().expect("openapi 版本")[..2].to_string(),
        "3."
    );
    assert!(
        doc["paths"]["/api/v1/cards"].is_object(),
        "cards 路径未入文档"
    );
    let (s2, page) = get_raw(&r, "/swagger-ui/");
    assert_eq!(s2, StatusCode::OK, "swagger 页不可达");
    assert!(
        page.windows(15)
            .any(|w| w.eq_ignore_ascii_case(b"swagger-ui"))
            || page.starts_with(b"<"),
        "swagger 页应是 HTML"
    );
}

// ── 第二册（T32）：卡组 / 设置 ────────────────────────────────────────────
// 每个用例一份临时用户库（%TEMP% 下），不碰真档。

/// 接了用户库的状态 + 临时用户目录（用完删）。
fn state_with_store(tag: &str) -> (ApiState, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("kz-api-test-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (st, recovered) = state()
        .with_user_db(&dir.join("user.db"), &dir.join("backups"))
        .expect("契约测试用户库");
    assert!(recovered.is_none(), "全新目录不该触发坏库恢复");
    (st, dir)
}

/// 任意方法 + 可选 Content-Type + 正文 → (状态码, JSON；无正文 = Null)。
fn send_ct(
    router: &axum::Router,
    method: &str,
    uri: &str,
    content_type: Option<&str>,
    body: &str,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(ct) = content_type {
        builder = builder.header("content-type", ct);
    }
    let req = builder.body(Body::from(body.to_owned())).expect("请求构造");
    let res = rt().block_on(async { router.clone().oneshot(req).await.expect("oneshot") });
    let status = res.status();
    let bytes = rt()
        .block_on(async { axum::body::to_bytes(res.into_body(), 32 * 1024 * 1024).await })
        .expect("响应体读取");
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).expect("响应 JSON 解析")
    };
    (status, value)
}

/// JSON 请求体（`body = None` = 无正文）。
fn send(router: &axum::Router, method: &str, uri: &str, body: Option<&str>) -> (StatusCode, Value) {
    let content_type = body.map(|_| "application/json");
    send_ct(router, method, uri, content_type, body.unwrap_or(""))
}

/// 断言统一错误体：状态码 + error.code，返回 message。
fn expect_error(status: StatusCode, code: &str, got: (StatusCode, Value), what: &str) -> String {
    let (got_status, body) = got;
    assert_eq!(got_status, status, "{what} → {body}");
    assert_eq!(body["error"]["code"], code, "{what} → {body}");
    body["error"]["message"]
        .as_str()
        .unwrap_or_else(|| panic!("{what} 错误体缺 message：{body}"))
        .to_owned()
}

/// 官方数据里第一张「国家 + 稀有度」的可构筑卡 id（数据更新不破测试）。
fn pick(data: &kz_core::OfficialData, nation: Nation, rarity: Rarity) -> String {
    data.cards
        .iter()
        .find(|c| c.nation == nation && c.rarity == rarity && c.buildable())
        .expect("官方数据里有满足条件的卡")
        .id
        .clone()
}

#[test]
fn decks_create_list_detail_roundtrip() {
    let (st, dir) = state_with_store("roundtrip");
    let r = router(st);
    let create = |body: &str| -> Value {
        let (status, deck) = send(&r, "POST", "/api/v1/decks", Some(body));
        assert_eq!(status, StatusCode::CREATED, "{body} → {deck}");
        deck
    };

    let first = create(r#"{"main_nation":"苏联","ally_nation":"美国"}"#);
    assert_eq!(first["name"], "苏联卡组 1"); // 默认名自动编号
    assert_eq!(first["mode"], "official");
    assert_eq!(first["main_nation"], "苏联");
    assert_eq!(first["ally_nation"], "美国");
    assert_eq!(first["total"], 0);
    assert_eq!(first["highlighted"], false);
    assert_eq!(first["violations"].as_array().map(Vec::len), Some(0));
    assert!(first["hq_name"].is_null() && first["cover_card_id"].is_null());
    assert!(first["main_cap"].is_null() && first["ally_cap"].is_null());
    assert!(first["created_at"].as_str().is_some_and(|s| !s.is_empty()));
    assert_eq!(first["created_at"], first["updated_at"]);
    assert_eq!(first["cards"].as_array().map(Vec::len), Some(0));

    // 列表里唯一的项 = 详情（同一种形状，字段逐个相等）
    let (status, list) = send(&r, "GET", "/api/v1/decks", None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 1);
    let id = first["id"].as_str().expect("id");
    let (status, detail) = send(&r, "GET", &format!("/api/v1/decks/{id}"), None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail, list["items"][0]);
    assert_eq!(detail["id"], id);

    // 显式命名（去掉首尾空白）；第二套默认编号接在第一套后面
    let named = create(r#"{"main_nation":"英国","ally_nation":"日本","name":"  英日快攻  "}"#);
    assert_eq!(named["name"], "英日快攻");
    assert_eq!(
        create(r#"{"main_nation":"苏联","ally_nation":"波兰"}"#)["name"],
        "苏联卡组 2"
    );
    let (_, list) = send(&r, "GET", "/api/v1/decks", None);
    assert_eq!(list["total"], 3);
    assert_eq!(list["items"].as_array().map(Vec::len), Some(3));

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn decks_create_rejects_bad_input_without_writing() {
    let (st, dir) = state_with_store("bad_input");
    let r = router(st);
    let bad = [
        (
            r#"{"main_nation":"火星","ally_nation":"美国"}"#,
            "主国不认识",
        ),
        (
            r#"{"main_nation":"苏联","ally_nation":"水星"}"#,
            "盟国不认识",
        ),
        (
            r#"{"main_nation":"中立","ally_nation":"美国"}"#,
            "中立当主国",
        ),
        (
            r#"{"main_nation":"苏联","ally_nation":"中立"}"#,
            "中立当盟国",
        ),
        (
            r#"{"main_nation":"苏联","ally_nation":"苏联"}"#,
            "盟国 = 主国",
        ),
        (
            r#"{"main_nation":"苏联","ally_nation":"美国","name":"   "}"#,
            "空白名字",
        ),
        (
            r#"{"main_nation":"苏联","ally_nation":"美国","nickname":"x"}"#,
            "不认识的字段",
        ),
        (
            r#"{"main_nation":"苏联","ally_nation":"美国""#,
            "截断的 JSON",
        ),
        (r#"{"main_nation":1,"ally_nation":"美国"}"#, "字段类型不符"),
        (r#"{}"#, "缺字段"),
    ];
    for (body, what) in bad {
        let message = expect_error(
            StatusCode::BAD_REQUEST,
            "bad_request",
            send(&r, "POST", "/api/v1/decks", Some(body)),
            what,
        );
        assert!(!message.is_empty(), "{what}：错误 message 为空");
    }
    let (_, list) = send(&r, "GET", "/api/v1/decks", None);
    assert_eq!(list["total"], 0, "被拒的请求不该落库");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn decks_patch_renames_and_puts_highlighted_first() {
    let (st, dir) = state_with_store("patch");
    let r = router(st);
    let create = |body: &str| -> String {
        let (status, deck) = send(&r, "POST", "/api/v1/decks", Some(body));
        assert_eq!(status, StatusCode::CREATED, "{body} → {deck}");
        deck["id"].as_str().expect("id").to_owned()
    };
    let a = create(r#"{"main_nation":"苏联","ally_nation":"美国"}"#);
    let b = create(r#"{"main_nation":"英国","ally_nation":"日本"}"#);
    let order = || -> Vec<String> {
        let (status, list) = send(&r, "GET", "/api/v1/decks", None);
        assert_eq!(status, StatusCode::OK);
        list["items"]
            .as_array()
            .expect("items")
            .iter()
            .map(|d| d["id"].as_str().expect("id").to_owned())
            .collect()
    };

    // 改名（去掉首尾空白）：响应与详情一致，不动高亮
    let (status, renamed) = send(
        &r,
        "PATCH",
        &format!("/api/v1/decks/{a}"),
        Some(r#"{"name":"  主力  "}"#),
    );
    assert_eq!(status, StatusCode::OK, "{renamed}");
    assert_eq!(renamed["name"], "主力");
    assert_eq!(renamed["highlighted"], false);
    let (_, detail) = send(&r, "GET", &format!("/api/v1/decks/{a}"), None);
    assert_eq!(detail["name"], "主力");

    // 高亮 = 置顶；取消 = 回到没高亮的一组
    let (status, lit) = send(
        &r,
        "PATCH",
        &format!("/api/v1/decks/{b}"),
        Some(r#"{"highlighted":true}"#),
    );
    assert_eq!(status, StatusCode::OK, "{lit}");
    assert_eq!(lit["highlighted"], true);
    assert_eq!(lit["name"], "英国卡组 1"); // 没给 name = 不改名
    assert_eq!(order(), [b.as_str(), a.as_str()]);
    let (status, off) = send(
        &r,
        "PATCH",
        &format!("/api/v1/decks/{b}"),
        Some(r#"{"highlighted":false}"#),
    );
    assert_eq!(status, StatusCode::OK, "{off}");
    assert_eq!(off["highlighted"], false);
    assert_eq!(order().len(), 2);

    // 拒绝：没给字段 / 空名字 / 类型不符 / 不认识的字段 / 不存在
    for body in [
        r#"{}"#,
        r#"{"name":"  "}"#,
        r#"{"highlighted":"yes"}"#,
        r#"{"highlited":true}"#,
    ] {
        expect_error(
            StatusCode::BAD_REQUEST,
            "bad_request",
            send(&r, "PATCH", &format!("/api/v1/decks/{a}"), Some(body)),
            body,
        );
    }
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        send(
            &r,
            "PATCH",
            "/api/v1/decks/nope",
            Some(r#"{"highlighted":true}"#),
        ),
        "改不存在的卡组",
    );
    // 被拒的修改一个都没落库
    let (_, detail) = send(&r, "GET", &format!("/api/v1/decks/{a}"), None);
    assert_eq!(detail["name"], "主力");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn decks_delete_is_soft_and_hides_the_row() {
    let (st, dir) = state_with_store("delete");
    let iron = pick(&st.data, Nation::SovietUnion, Rarity::Iron);
    let r = router(st);
    let (_, a) = send(
        &r,
        "POST",
        "/api/v1/decks",
        Some(r#"{"main_nation":"苏联","ally_nation":"美国"}"#),
    );
    let a = a["id"].as_str().expect("id").to_owned();

    let (status, body) = send(&r, "DELETE", &format!("/api/v1/decks/{a}"), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(body.is_null(), "204 不该带正文：{body}");

    // 软删行视同不存在：详情 / 改 / 加卡 / 再删都是 404，列表里也没有
    let gone = format!("/api/v1/decks/{a}");
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        send(&r, "GET", &gone, None),
        "详情",
    );
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        send(&r, "PATCH", &gone, Some(r#"{"highlighted":true}"#)),
        "改名",
    );
    let add = format!("{{\"card_id\":\"{iron}\"}}");
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        send(&r, "POST", &format!("{gone}/cards"), Some(&add)),
        "加卡",
    );
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        send(&r, "DELETE", &gone, None),
        "再删",
    );
    let (_, list) = send(&r, "GET", "/api/v1/decks", None);
    assert_eq!(list["total"], 0);

    // 软删的名号会被复用：再建同主国的卡组又是「苏联卡组 1」（界面 / 存储 / 接口三处
    // 现状一致；回收站恢复时的撞名处理随第四册）。
    let (status, b) = send(
        &r,
        "POST",
        "/api/v1/decks",
        Some(r#"{"main_nation":"苏联","ally_nation":"美国"}"#),
    );
    assert_eq!(status, StatusCode::CREATED, "{b}");
    assert_eq!(b["name"], "苏联卡组 1");
    assert_ne!(b["id"], a.as_str());

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn decks_add_card_goes_through_rules() {
    let (st, dir) = state_with_store("add_card");
    let iron = pick(&st.data, Nation::SovietUnion, Rarity::Iron);
    let gold = pick(&st.data, Nation::SovietUnion, Rarity::Gold);
    let british = pick(&st.data, Nation::UnitedKingdom, Rarity::Iron);
    let r = router(st);
    let create = |body: &str| -> String {
        let (status, deck) = send(&r, "POST", "/api/v1/decks", Some(body));
        assert_eq!(status, StatusCode::CREATED, "{body} → {deck}");
        deck["id"].as_str().expect("id").to_owned()
    };
    let su = create(r#"{"main_nation":"苏联","ally_nation":"美国"}"#);
    let uk = create(r#"{"main_nation":"英国","ally_nation":"日本"}"#);
    let add = |deck: &str, card: &str| -> (StatusCode, Value) {
        send(
            &r,
            "POST",
            &format!("/api/v1/decks/{deck}/cards"),
            Some(&format!("{{\"card_id\":\"{card}\"}}")),
        )
    };

    // 铁卡同名上限 4：前 4 次加进去，第 5 次被拒且不落库
    for n in 1..=4 {
        let (status, deck) = add(&su, &iron);
        assert_eq!(status, StatusCode::OK, "第 {n} 次加铁卡 → {deck}");
        assert_eq!(deck["total"], n);
        assert_eq!(deck["cards"][0]["card_id"], iron.as_str());
        assert_eq!(deck["cards"][0]["count"], n);
    }
    let message = expect_error(
        StatusCode::CONFLICT,
        "rule_rejected",
        add(&su, &iron),
        "第 5 张铁卡",
    );
    assert!(message.contains("同名上限"), "原因应是同名上限：{message}");
    let (_, detail) = send(&r, "GET", &format!("/api/v1/decks/{su}"), None);
    assert_eq!(detail["total"], 4);

    // 金卡同名上限 1
    assert_eq!(add(&su, &gold).0, StatusCode::OK);
    expect_error(
        StatusCode::CONFLICT,
        "rule_rejected",
        add(&su, &gold),
        "第 2 张金卡",
    );

    // 国家不符：苏联卡进英日卡组被拒、一张不进；英国卡进得去（拒绝是因为规则，不是端点坏了）
    let message = expect_error(
        StatusCode::CONFLICT,
        "rule_rejected",
        add(&uk, &iron),
        "苏联卡进英日卡组",
    );
    assert!(
        message.contains("不属于主国"),
        "原因应是国家不符：{message}"
    );
    let (_, detail) = send(&r, "GET", &format!("/api/v1/decks/{uk}"), None);
    assert_eq!(detail["total"], 0);
    let (status, deck) = add(&uk, &british);
    assert_eq!(status, StatusCode::OK, "{deck}");
    assert_eq!(deck["total"], 1);

    // 不存在的卡 / 卡组
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        add(&uk, "no_such_card"),
        "不存在的卡",
    );
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        add("no_such_deck", &iron),
        "不存在的卡组",
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn settings_defaults_then_validated_writes() {
    let (st, dir) = state_with_store("settings");
    let r = router(st);
    let (_, all) = send(&r, "GET", "/api/v1/settings", None);
    let settings = all["settings"].as_object().expect("settings 对象");
    // 键表的键都在，且是缺省值
    assert_eq!(settings.len(), kz_core::settings::ALL_KEYS.len());
    for key in kz_core::settings::ALL_KEYS {
        assert!(settings.contains_key(*key), "缺设置键 {key}");
    }
    assert_eq!(settings["confirm_delete_deck"], true);
    assert_eq!(settings["serve_enabled"], false);
    assert_eq!(settings["diy_cap"], 0);
    assert_eq!(settings["font_path"], Value::Null);
    assert_eq!(settings["shortcuts"]["delete_deck"][0], "Delete");

    // 读单键（缺行 = 缺省值）
    let (status, one) = send(&r, "GET", "/api/v1/settings/confirm_delete_deck", None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(one["key"], "confirm_delete_deck");
    assert_eq!(one["value"], true);

    // 写单键：响应、单键读、全量读三处一致
    let (status, put) = send(
        &r,
        "PUT",
        "/api/v1/settings/confirm_delete_deck",
        Some(r#"{"value":false}"#),
    );
    assert_eq!(status, StatusCode::OK, "{put}");
    assert_eq!(put["value"], false);
    let (_, one) = send(&r, "GET", "/api/v1/settings/confirm_delete_deck", None);
    assert_eq!(one["value"], false);
    let (_, all) = send(&r, "GET", "/api/v1/settings", None);
    assert_eq!(all["settings"]["confirm_delete_deck"], false);
    // 只动了这一个键
    assert_eq!(all["settings"]["confirm_delete_card"], true);
    assert_eq!(all["settings"]["diy_cap"], 0);
    let (status, put) = send(
        &r,
        "PUT",
        "/api/v1/settings/diy_cap",
        Some(r#"{"value":3}"#),
    );
    assert_eq!(status, StatusCode::OK, "{put}");
    assert_eq!(put["value"], 3);

    // 拒绝：类型不符 / 越界 / 不认识的字段 / 坏 JSON / 未知键
    for (key, body, what) in [
        (
            "confirm_delete_deck",
            r#"{"value":"yes"}"#,
            "布尔键给了字符串",
        ),
        ("diy_cap", r#"{"value":300}"#, "上限越界"),
        ("shortcuts", r#"{"value":{"fly":["X"]}}"#, "未知快捷键动作"),
        ("confirm_delete_deck", r#"{"val":false}"#, "不认识的字段"),
        ("confirm_delete_deck", r#"{"value":"#, "坏 JSON"),
    ] {
        expect_error(
            StatusCode::BAD_REQUEST,
            "bad_request",
            send(&r, "PUT", &format!("/api/v1/settings/{key}"), Some(body)),
            what,
        );
    }
    // 未知键：读和写都是 404（路径指向的资源不存在）
    for (method, body) in [("GET", None), ("PUT", Some(r#"{"value":1}"#))] {
        expect_error(
            StatusCode::NOT_FOUND,
            "not_found",
            send(&r, method, "/api/v1/settings/no_such_key", body),
            "未知键",
        );
    }
    // 被拒的写入一个都没落库
    let (_, all) = send(&r, "GET", "/api/v1/settings", None);
    assert_eq!(all["settings"]["diy_cap"], 3);
    assert!(all["settings"].get("no_such_key").is_none());

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn write_endpoints_reject_non_json_bodies() {
    let (st, dir) = state_with_store("non_json");
    let r = router(st);
    let targets = [
        ("POST", "/api/v1/decks"),
        ("PATCH", "/api/v1/decks/any"),
        ("POST", "/api/v1/decks/any/cards"),
        ("PUT", "/api/v1/settings/diy_cap"),
    ];
    for (method, uri) in targets {
        // 浏览器跨站表单能发出来的类型；以及没带 Content-Type
        for ct in [
            Some("text/plain"),
            Some("application/x-www-form-urlencoded"),
            None,
        ] {
            let what = format!("{method} {uri}（Content-Type = {ct:?}）");
            let message = expect_error(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "unsupported_media_type",
                send_ct(&r, method, uri, ct, r#"{"value":1}"#),
                &what,
            );
            assert!(!message.is_empty());
        }
    }
    // 一个都没写进去
    let (_, list) = send(&r, "GET", "/api/v1/decks", None);
    assert_eq!(list["total"], 0);
    let (_, all) = send(&r, "GET", "/api/v1/settings", None);
    assert_eq!(all["settings"]["diy_cap"], 0);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn second_volume_needs_user_db_but_first_does_not() {
    let st = state();
    let iron = pick(&st.data, Nation::SovietUnion, Rarity::Iron);
    let r = router(st);
    let add = format!("{{\"card_id\":\"{iron}\"}}");
    let second = [
        ("GET", "/api/v1/decks", None),
        ("GET", "/api/v1/decks/any", None),
        (
            "POST",
            "/api/v1/decks",
            Some(r#"{"main_nation":"苏联","ally_nation":"美国"}"#),
        ),
        (
            "PATCH",
            "/api/v1/decks/any",
            Some(r#"{"highlighted":true}"#),
        ),
        ("DELETE", "/api/v1/decks/any", None),
        ("POST", "/api/v1/decks/any/cards", Some(add.as_str())),
        ("GET", "/api/v1/settings", None),
        ("GET", "/api/v1/settings/diy_cap", None),
        ("PUT", "/api/v1/settings/diy_cap", Some(r#"{"value":1}"#)),
    ];
    for (method, uri, body) in second {
        expect_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "store_unavailable",
            send(&r, method, uri, body),
            &format!("{method} {uri}"),
        );
    }
    // 第一册端点不依赖用户库
    let (status, body) = get(&r, "/api/v1/health");
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    let (status, _) = get(&r, "/api/v1/cards?limit=1");
    assert_eq!(status, StatusCode::OK);
}

#[test]
fn openapi_covers_second_volume() {
    let r = router(state());
    let (status, doc) = get(&r, "/api/v1/openapi.json");
    assert_eq!(status, StatusCode::OK);
    let paths = doc["paths"].as_object().expect("paths");
    for (path, methods) in [
        ("/api/v1/decks", ["get", "post"].as_slice()),
        ("/api/v1/decks/{id}", ["get", "patch", "delete"].as_slice()),
        ("/api/v1/decks/{id}/cards", ["post"].as_slice()),
        ("/api/v1/settings", ["get"].as_slice()),
        ("/api/v1/settings/{key}", ["get", "put"].as_slice()),
    ] {
        let item = paths
            .get(path)
            .unwrap_or_else(|| panic!("openapi 缺路径 {path}"));
        for method in methods {
            assert!(item.get(*method).is_some(), "openapi 缺 {method} {path}");
        }
    }
    for schema in [
        "DeckDto",
        "DeckCardDto",
        "CreateDeckRequest",
        "SettingsResponse",
        "SettingDto",
    ] {
        assert!(
            doc["components"]["schemas"].get(schema).is_some(),
            "openapi 缺 schema {schema}"
        );
    }
}

// ════════════════════════════════════════════════════════════════════
// 第三册（T46）：导入 / 导出（码 / 文本 / 图片）
// ════════════════════════════════════════════════════════════════════

const SAMPLE_CODE: &str = "%%45|7Z8C8i8O8Y919bDZg6iPiSiWjWlmo5pkqLqTrjvewqyX;bPiTj1of;g8ggmI;";

fn data_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

/// 实样文本卡表「宇 宙 苏」（802 字节 / 39 张）。
fn sample_text() -> String {
    std::fs::read_to_string(
        data_dir().join("../资料_reference/卡牌数据库_cards-md/卡组/宇 宙 苏.txt"),
    )
    .expect("实样文本")
}

/// 带卡组图资源的装配（卡图/图标/字体都是仓库里的真实文件）。
fn state_with_images(tag: &str) -> ApiState {
    let (st, _dir) = state_with_store(tag);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let assets = kz_api::ImageAssets::load(
        &root.join("../../data/卡牌图片_images"),
        &root.join("../kz-app/assets/nations"),
        &root.join("../kz-app/assets/fonts"),
    )
    .expect("卡组图资源装配");
    st.with_image_assets(assets)
}

fn import(router: &axum::Router, content: &str) -> (StatusCode, Value) {
    let body = serde_json::json!({ "content": content }).to_string();
    send(router, "POST", "/api/v1/decks/import", Some(&body))
}

#[test]
fn import_code_roundtrips_to_same_code() {
    let (st, _dir) = state_with_store("io-code");
    let r = router(st);
    let (status, deck) = import(&r, SAMPLE_CODE);
    assert_eq!(status, StatusCode::CREATED, "{deck}");
    assert_eq!(deck["total"], 39);
    assert_eq!(deck["main_nation"], "苏联");
    assert_eq!(deck["ally_nation"], "美国");
    assert_eq!(deck["name"], "苏联卡组 1", "码无名称行 → 自动编号");
    assert!(deck["hq_name"].is_null(), "码不含 HQ");
    assert_eq!(deck["violations"].as_array().map(Vec::len), Some(0));

    let id = deck["id"].as_str().expect("id");
    let (status, out) = get(&r, &format!("/api/v1/decks/{id}/export?format=code"));
    assert_eq!(status, StatusCode::OK, "{out}");
    assert_eq!(out["format"], "code");
    assert_eq!(out["content"], SAMPLE_CODE, "导出码与实样逐字节一致");
}

#[test]
fn import_text_keeps_name_hq_and_count() {
    let (st, _dir) = state_with_store("io-text");
    let r = router(st);
    let (status, deck) = import(&r, &sample_text());
    assert_eq!(status, StatusCode::CREATED, "{deck}");
    assert_eq!(deck["name"], "宇 宙 苏", "名称行保留（决策 #96 口径延伸）");
    assert_eq!(deck["hq_name"], "布良斯克");
    assert_eq!(deck["total"], 39);
    assert_eq!(deck["cards"].as_array().map(Vec::len), Some(29));

    let id = deck["id"].as_str().expect("id");
    let (status, out) = get(&r, &format!("/api/v1/decks/{id}/export?format=text"));
    assert_eq!(status, StatusCode::OK, "{out}");
    let content = out["content"].as_str().expect("content");
    assert!(
        content.starts_with("宇 宙 苏\nMajor power: Soviet\n"),
        "{content}"
    );
    assert!(content.trim_end().ends_with(SAMPLE_CODE), "{content}");
    // 回读：导出文本再解析 = 同一份卡表（顺序 = 规范序，费用升序）。
    let data = state().data;
    let reparsed = kz_core::parse_text(content, &data);
    assert!(reparsed.errors.is_empty(), "{:?}", reparsed.errors);
    assert_eq!(reparsed.cards.len(), 29);
    let total: u16 = reparsed.cards.iter().map(|(_, n)| *n as u16).sum();
    assert_eq!(total, 39);
    // 文本按国家分段，段内费用升序（决策 #95① 规范序）。
    let mut prev: Option<(kz_core::Nation, Option<u8>)> = None;
    for (id, _) in &reparsed.cards {
        let card = data.card(id).expect("官方卡");
        if let Some((pn, pc)) = prev {
            if pn == card.nation {
                assert!(pc <= card.cost, "段内费用升序：{id}");
            }
        }
        prev = Some((card.nation, card.cost));
    }
}

#[test]
fn import_rejects_bad_text_with_line_details() {
    let (st, _dir) = state_with_store("io-bad");
    let r = router(st);
    let bad = "测试名\nMajor power: Soviet\nAlly: USA\n\nSoviet:\n1x (1K) 不存在的卡\n";
    let (status, body) = import(&r, bad);
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "import_rejected");
    let details = body["error"]["details"].as_array().expect("details");
    assert_eq!(details.len(), 1, "{body}");
    assert!(details[0].as_str().unwrap().contains("第 6 行"), "{body}");
    // 不写库
    let (_, list) = get(&r, "/api/v1/decks");
    assert_eq!(list["total"], 0, "{list}");
}

/// 导入不是后门：超过 39 张总数 / 同名 / 盟国上限的文本整份拒绝，且不落库。
/// 修复前 `parse_text` 只查语法，一段文本能落库成几百张的卡组（`total_count` u16 溢出）。
#[test]
fn import_rejects_cards_over_rules() {
    let (st, _dir) = state_with_store("io-caps");
    let data = st.data.clone();
    // 取 15 张不同的主国铁卡（同名上限 4），每张 3 张 = 45 > 39 → 只触总数上限。
    let picks: Vec<(String, u8)> = data
        .cards
        .iter()
        .filter(|c| c.nation == Nation::SovietUnion && c.buildable() && c.rarity == Rarity::Iron)
        .take(15)
        .map(|c| (c.name.clone(), c.cost.unwrap_or(0)))
        .collect();
    assert_eq!(picks.len(), 15, "数据里应有足够的苏联铁卡");
    let mut text = String::from("Major power: Soviet\nAlly: USA\n\nSoviet:\n");
    for (name, cost) in &picks {
        text.push_str(&format!("3x ({cost}K) {name}\n"));
    }
    text.push_str("\nUSA:\n");
    let r = router(st);
    let (status, body) = import(&r, &text);
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "import_rejected");
    let details = body["error"]["details"].as_array().expect("details");
    assert!(
        details
            .iter()
            .any(|d| d.as_str().is_some_and(|s| s.contains("总数"))),
        "应给出总数上限原因：{body}"
    );
    // 不写库
    let (_, list) = get(&r, "/api/v1/decks");
    assert_eq!(list["total"], 0, "{list}");
}

#[test]
fn import_empty_and_too_long_rejected() {
    let (st, _dir) = state_with_store("io-empty");
    let r = router(st);
    let (status, body) = import(&r, "   ");
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
    let huge = "x".repeat(200_001);
    let (status, body) = import(&r, &huge);
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
}

#[test]
fn import_without_store_is_503() {
    let r = router(state());
    let (status, body) = import(&r, SAMPLE_CODE);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "store_unavailable");
}

#[test]
fn export_errors_shape() {
    let (st, _dir) = state_with_store("io-err");
    let r = router(st);
    let (status, body) = get(&r, "/api/v1/decks/nope/export?format=code");
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    let (_, deck) = import(&r, SAMPLE_CODE);
    let id = deck["id"].as_str().unwrap();
    let (status, body) = get(&r, &format!("/api/v1/decks/{id}/export?format=pdf"));
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["error"]["code"], "bad_request");
}

#[test]
fn export_image_returns_png() {
    let r = router(state_with_images("io-img"));
    let (_, deck) = import(&r, &sample_text());
    let id = deck["id"].as_str().unwrap();

    let res = rt().block_on(async {
        r.clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/decks/{id}/export?format=image"))
                    .body(Body::empty())
                    .expect("请求构造"),
            )
            .await
            .expect("oneshot")
    });
    assert_eq!(res.status(), StatusCode::OK);
    let ct = res
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    assert_eq!(ct, "image/png");
    let cd = res
        .headers()
        .get("content-disposition")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    assert!(cd.contains("filename*=UTF-8''"), "{cd}");
    let bytes = rt()
        .block_on(async { axum::body::to_bytes(res.into_body(), 32 * 1024 * 1024).await })
        .expect("响应体");
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "PNG 魔数");
    let img = image::load_from_memory(&bytes).expect("PNG 可解码");
    assert_eq!((img.width(), img.height()), (1620, 974), "4×10 卡组图");
}

#[test]
fn export_image_without_assets_is_503() {
    let (st, _dir) = state_with_store("io-noimg");
    let r = router(st);
    let (_, deck) = import(&r, SAMPLE_CODE);
    let id = deck["id"].as_str().unwrap();
    let (status, body) = get(&r, &format!("/api/v1/decks/{id}/export?format=image"));
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(body["error"]["code"], "image_unavailable");
}

#[test]
fn openapi_has_third_volume_paths() {
    let r = router(state());
    let (status, doc) = get(&r, "/api/v1/openapi.json");
    assert_eq!(status, StatusCode::OK);
    let paths = doc["paths"].as_object().expect("paths");
    assert!(
        paths.get("/api/v1/decks/import").is_some(),
        "缺 decks/import"
    );
    assert!(
        paths.get("/api/v1/decks/{id}/export").is_some(),
        "缺 decks/{{id}}/export"
    );
    for schema in ["ImportRequest", "ExportQuery", "ExportDto"] {
        assert!(
            doc["components"]["schemas"].get(schema).is_some(),
            "缺 schema {schema}"
        );
    }
}

// ── 第 4 册（T52）：克隆 / 封面 / 回收站 / 压缩包 / 卡组统计 ────────────────

/// 建一套官方卡组（默认名），返回 DeckDto。
fn create_deck(r: &axum::Router, main: &str, ally: &str) -> Value {
    let (status, deck) = send(
        r,
        "POST",
        "/api/v1/decks",
        Some(&format!(
            r#"{{"main_nation":"{main}","ally_nation":"{ally}"}}"#
        )),
    );
    assert_eq!(status, StatusCode::CREATED, "{deck}");
    deck
}

/// 往卡组加一张可构筑苏联卡，返回卡 id（封面 / 统计用例的垫料）。
fn add_one_card(r: &axum::Router, deck_id: &str) -> String {
    let list = get_list(r, "?nations=苏联&pools=可构筑&limit=1");
    let card_id = list["items"][0]["id"].as_str().expect("卡 id").to_owned();
    let (status, body) = send(
        r,
        "POST",
        &format!("/api/v1/decks/{deck_id}/cards"),
        Some(&format!(r#"{{"card_id":"{card_id}"}}"#)),
    );
    assert_eq!(status, StatusCode::OK, "{body}");
    card_id
}

/// 任意方法 + 原始字节体 → (状态码, JSON；不可解析 = Null)。
fn send_bytes(
    router: &axum::Router,
    method: &str,
    uri: &str,
    content_type: &str,
    body: Vec<u8>,
) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", content_type)
        .body(Body::from(body))
        .expect("请求构造");
    let res = rt().block_on(async { router.clone().oneshot(req).await.expect("oneshot") });
    let status = res.status();
    let bytes = rt()
        .block_on(async { axum::body::to_bytes(res.into_body(), 64 * 1024 * 1024).await })
        .expect("响应体读取");
    let value = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap_or(Value::Null)
    };
    (status, value)
}

#[test]
fn decks_clone_creates_numbered_copy() {
    let (st, dir) = state_with_store("clone");
    let r = router(st);
    let src = create_deck(&r, "苏联", "美国");
    let id = src["id"].as_str().expect("id").to_owned();

    let (status, clone) = send(&r, "POST", &format!("/api/v1/decks/{id}/clone"), None);
    assert_eq!(status, StatusCode::CREATED, "{clone}");
    assert_eq!(clone["name"], "苏联卡组 1 2", "克隆名 = 原名 + 副本序号");
    assert_ne!(clone["id"], id, "新 id");
    assert_eq!(clone["total"], src["total"], "卡表内容一致");
    assert_eq!(clone["updated_at"], clone["created_at"], "时间为克隆时刻");

    let (status, list) = send(&r, "GET", "/api/v1/decks", None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 2, "源 + 克隆");

    let (status, body) = send(&r, "POST", "/api/v1/decks/nope/clone", None);
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn decks_cover_sets_and_rejects_outside_card() {
    let (st, dir) = state_with_store("cover4");
    let r = router(st);
    let deck = create_deck(&r, "苏联", "美国");
    let id = deck["id"].as_str().expect("id").to_owned();
    let card = add_one_card(&r, &id);

    let (status, body) = send(
        &r,
        "PUT",
        &format!("/api/v1/decks/{id}/cover"),
        Some(&format!(r#"{{"card_id":"{card}"}}"#)),
    );
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["cover_card_id"], card.as_str(), "#102 直接覆盖");

    // 组外卡 → 400（封面必须取自组内卡）。
    let (status, body) = send(
        &r,
        "PUT",
        &format!("/api/v1/decks/{id}/cover"),
        Some(r#"{"card_id":"zz-not-exist"}"#),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let (status, _) = send(
        &r,
        "PUT",
        "/api/v1/decks/nope/cover",
        Some(r#"{"card_id":"x"}"#),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn trash_restore_and_purge_flow() {
    let (st, dir) = state_with_store("trash4");
    let r = router(st);
    let a = create_deck(&r, "苏联", "美国");
    create_deck(&r, "英国", "日本");
    let a_id = a["id"].as_str().expect("id").to_owned();

    // 软删 A（第二册口径：204 无正文；confirm_delete_deck 只在界面）。
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/decks/{a_id}"), None);
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, trash) = send(&r, "GET", "/api/v1/trash", None);
    assert_eq!(status, StatusCode::OK, "{trash}");
    assert_eq!(trash["total"], 1);
    assert_eq!(trash["items"][0]["id"], a_id.as_str());
    assert_eq!(trash["items"][0]["name"], "苏联卡组 1");

    // 恢复 → 卡组回列表、回收站清空。
    let (status, body) = send(&r, "POST", &format!("/api/v1/trash/{a_id}/restore"), None);
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["id"], a_id.as_str());
    let (_, trash) = send(&r, "GET", "/api/v1/trash", None);
    assert_eq!(trash["total"], 0);
    let (_, list) = send(&r, "GET", "/api/v1/decks", None);
    assert_eq!(list["total"], 2);

    // 彻底删除 → 卡组消失。
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/decks/{a_id}"), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = send(&r, "DELETE", &format!("/api/v1/trash/{a_id}"), None);
    assert_eq!(status, StatusCode::OK, "{body}");
    let (_, list) = send(&r, "GET", "/api/v1/decks", None);
    assert_eq!(list["total"], 1, "只剩 B");
    let (_, trash) = send(&r, "GET", "/api/v1/trash", None);
    assert_eq!(trash["total"], 0);

    // 不存在的条目 → 404。
    let (status, _) = send(&r, "POST", &format!("/api/v1/trash/{a_id}/restore"), None);
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/trash/{a_id}"), None);
    assert_eq!(status, StatusCode::NOT_FOUND);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn packs_export_then_import_roundtrip() {
    let (st, dir) = state_with_store("packs");
    let r = router(st);
    for (m, a) in [("苏联", "美国"), ("英国", "日本"), ("苏联", "美国")] {
        create_deck(&r, m, a);
    }

    let (status, zip) = get_raw(&r, "/api/v1/packs/export");
    assert_eq!(status, StatusCode::OK, "导出失败");
    assert!(zip.starts_with(b"PK"), "zip 魔数");
    assert!(zip.len() > 500, "zip 应含 manifest + decks.json + README");

    // images=true 而本装配没接资源 → 503。
    let (status, _) = get_raw(&r, "/api/v1/packs/export?images=true");
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "image_unavailable");
    let (status, _) = get_raw(&r, "/api/v1/packs/export?images=maybe");
    assert_eq!(status, StatusCode::BAD_REQUEST, "未知 images 值");

    // 同库再导入：3 套全成功，同名改 (2)（报告含名称与张数）。
    let (status, report) = send_bytes(
        &r,
        "POST",
        "/api/v1/packs/import",
        "application/zip",
        zip.to_vec(),
    );
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["imported"], 3);
    assert_eq!(report["skipped"].as_array().map(Vec::len), Some(0));
    assert_eq!(report["errors"].as_array().map(Vec::len), Some(0));
    let names: Vec<&str> = report["decks"]
        .as_array()
        .expect("decks")
        .iter()
        .map(|d| d["name"].as_str().expect("name"))
        .collect();
    assert!(names.contains(&"苏联卡组 1 (2)"), "同名改 (2)：{names:?}");
    assert!(names.contains(&"英国卡组 1 (2)"));
    assert!(names.contains(&"苏联卡组 2 (2)"));
    let (_, list) = send(&r, "GET", "/api/v1/decks", None);
    assert_eq!(list["total"], 6, "3 源 + 3 导入");

    // 坏字节 → 400 统一错误体。
    let (status, body) = send_bytes(
        &r,
        "POST",
        "/api/v1/packs/import",
        "application/zip",
        b"not a zip".to_vec(),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "bad_request");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn decks_stats_counts_modes_and_nations() {
    let (st, dir) = state_with_store("stats4");
    let r = router(st);
    let a = create_deck(&r, "苏联", "美国");
    create_deck(&r, "苏联", "美国");
    create_deck(&r, "英国", "日本");
    let a_id = a["id"].as_str().expect("id");
    let (status, _) = send(
        &r,
        "PATCH",
        &format!("/api/v1/decks/{a_id}"),
        Some(r#"{"highlighted":true}"#),
    );
    assert_eq!(status, StatusCode::OK);

    let (status, stats) = send(&r, "GET", "/api/v1/decks/stats", None);
    assert_eq!(status, StatusCode::OK, "{stats}");
    assert_eq!(stats["total"], 3);
    assert_eq!(stats["official"], 3);
    assert_eq!(stats["diy"], 0);
    assert_eq!(stats["highlighted"], 1);
    assert_eq!(stats["by_main_nation"]["苏联"], 2);
    assert_eq!(stats["by_main_nation"]["英国"], 1);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn openapi_contains_fourth_book() {
    let r = router(state());
    let (_, doc) = get(&r, "/api/v1/openapi.json");
    for p in [
        "/api/v1/decks/{id}/clone",
        "/api/v1/decks/{id}/cover",
        "/api/v1/decks/stats",
        "/api/v1/trash",
        "/api/v1/trash/{id}/restore",
        "/api/v1/trash/{id}",
        "/api/v1/packs/export",
        "/api/v1/packs/import",
    ] {
        assert!(doc["paths"].get(p).is_some(), "openapi 缺第 4 册路径 {p}");
    }
    for s in [
        "ImportReportDto",
        "TrashListResponse",
        "DeckStatsResponse",
        "CoverRequest",
    ] {
        assert!(
            doc["components"]["schemas"].get(s).is_some(),
            "缺 schema {s}"
        );
    }
}
