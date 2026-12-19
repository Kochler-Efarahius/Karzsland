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
    std::fs::read_to_string(data_dir().join("../docs/reference/cards-md/卡组/宇 宙 苏.txt"))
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

/// B6b-1 任务 1：卡组含不可构筑卡（直插脏数据，导入路径本就进不来）→ text 导出与
/// code 导出同一错误响应（409 rule_rejected，状态码与错误体全等）。
/// 修复前 text 分支吞掉编码错误，返回 200 + 缺末行卡组码的文本。
#[test]
fn export_text_unbuildable_deck_matches_code_error() {
    use kz_core::deck::{Deck, MODE_OFFICIAL};
    let (st, _dir) = state_with_store("io-unbuildable");
    let bad = st
        .data
        .cards
        .iter()
        .find(|c| !c.buildable())
        .expect("官方数据含不可构筑卡")
        .clone();
    let mut cards = std::collections::BTreeMap::new();
    cards.insert(bad.id.clone(), 1u8);
    let deck = Deck {
        id: "dirty-unbuildable".to_owned(),
        name: "脏卡组".to_owned(),
        mode: MODE_OFFICIAL.to_owned(),
        main_nation: Nation::SovietUnion,
        ally_nation: Nation::UnitedStates,
        hq_name: None,
        cards,
        cover_card_id: None,
        highlighted: false,
        main_cap: None,
        ally_cap: None,
        ally_gold_allowed: None,
        created_at: "2026-12-18T00:00:00Z".to_owned(),
        updated_at: "2026-12-18T00:00:00Z".to_owned(),
    };
    st.store
        .as_ref()
        .expect("契约测试已接用户库")
        .lock()
        .expect("库锁")
        .as_mut()
        .expect("库")
        .deck_insert(&deck)
        .expect("直插脏卡组");
    let r = router(st);
    let (code_status, code_body) = get(&r, "/api/v1/decks/dirty-unbuildable/export?format=code");
    let (text_status, text_body) = get(&r, "/api/v1/decks/dirty-unbuildable/export?format=text");
    assert_eq!(code_status, StatusCode::CONFLICT, "{code_body}");
    assert_eq!(code_body["error"]["code"], "rule_rejected", "{code_body}");
    assert_eq!(
        text_status, code_status,
        "text 与 code 同状态码：{text_body}"
    );
    assert_eq!(text_body, code_body, "text 与 code 同错误体");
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

// ── 第 5 册（T61）：测评白板 ─────────────────────────────────────────────

/// 建一块白板（缺省标题），返回 BoardDto。
fn create_board(r: &axum::Router) -> Value {
    let (status, board) = send(r, "POST", "/api/v1/boards", Some("{}"));
    assert_eq!(status, StatusCode::CREATED, "{board}");
    board
}

/// 测试用 1×1 PNG 字节（image dev-dep 现编码，不用落盘样张）。
fn one_px_png() -> Vec<u8> {
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgba8(1, 1)
        .write_to(&mut buf, image::ImageFormat::Png)
        .expect("编码 1px PNG");
    buf.into_inner()
}

#[test]
fn boards_crud_roundtrip() {
    let (st, dir) = state_with_store("boards_crud");
    let r = router(st);

    // 新建：默认标题「测评白板 1」，空画布，尾接 sort_order 0。
    let (status, b1) = send(&r, "POST", "/api/v1/boards", Some("{}"));
    assert_eq!(status, StatusCode::CREATED, "{b1}");
    assert_eq!(b1["title"], "测评白板 1");
    assert_eq!(b1["sort_order"], 0);
    assert_eq!(b1["object_count"], 0);
    assert_eq!(b1["data"]["version"], 1);
    assert_eq!(b1["data"]["objects"].as_array().map(Vec::len), Some(0));
    assert!(b1["id"].as_str().is_some_and(|s| s.starts_with('b')));
    let id = b1["id"].as_str().expect("id").to_owned();

    // 第二块：默认标题递增 + sort_order 尾接。
    let (_, b2) = send(
        &r,
        "POST",
        "/api/v1/boards",
        Some(r#"{"title":"  欧靶 01  "}"#),
    );
    assert_eq!(b2["title"], "欧靶 01", "显式标题去首尾空白");
    assert_eq!(b2["sort_order"], 1);
    let (_, third) = send(&r, "POST", "/api/v1/boards", Some("{}"));
    assert_eq!(third["title"], "测评白板 2", "默认标题按活动标题最大号 +1");

    // 列表 = 标签序（sort_order 升序）；详情与列表项同形状。
    let (status, list) = send(&r, "GET", "/api/v1/boards", None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 3);
    assert_eq!(list["items"][0]["id"], id.as_str(), "sort_order 0 在前");
    let (status, detail) = send(&r, "GET", &format!("/api/v1/boards/{id}"), None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail, list["items"][0]);

    // 全量保存：标题 + 画布内容（一个矩形对象）→ 详情回读一致。
    let put_body = r##"{"title":"测评结论","data":{"version":1,"objects":[{"kind":"shape",
        "shape":"rect","pos":{"x":40,"y":40},"size":{"w":120,"h":80},
        "rotation":0,"color":"#1B1D19"}]}}"##;
    let (status, saved) = send(&r, "PUT", &format!("/api/v1/boards/{id}"), Some(put_body));
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["title"], "测评结论");
    assert_eq!(saved["object_count"], 1);
    let (status, detail) = send(&r, "GET", &format!("/api/v1/boards/{id}"), None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["data"]["objects"][0]["kind"], "shape");

    // 形状校验：version 缺失 = 400；空标题 = 400；不认识的字段 = 400。
    let (status, body) = send(
        &r,
        "PUT",
        &format!("/api/v1/boards/{id}"),
        Some(r#"{"title":"x","data":{"objects":[]}}"#),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = send(
        &r,
        "PUT",
        &format!("/api/v1/boards/{id}"),
        Some(r#"{"title":"   ","data":{"version":1}}"#),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let (status, body) = send(&r, "POST", "/api/v1/boards", Some(r#"{"nam":"x"}"#));
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    // 软删：204 → 详情 404、列表少一块。
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/boards/{id}"), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(&r, "GET", &format!("/api/v1/boards/{id}"), None);
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, list) = send(&r, "GET", "/api/v1/boards", None);
    assert_eq!(list["total"], 2, "软删行不出列表");
    // 不存在板 PUT / DELETE = 404。
    let (status, _) = send(
        &r,
        "PUT",
        "/api/v1/boards/nope",
        Some(r#"{"title":"x","data":{"version":1}}"#),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(&r, "DELETE", "/api/v1/boards/nope", None);
    assert_eq!(status, StatusCode::NOT_FOUND);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn boards_add_card_enforces_no_duplicate() {
    let (st, dir) = state_with_store("boards_card");
    let card_id = pick(&st.data, Nation::SovietUnion, Rarity::Iron);
    let other = pick(&st.data, Nation::SovietUnion, Rarity::Gold);
    let r = router(st);
    let board = create_board(&r);
    let id = board["id"].as_str().expect("id").to_owned();

    // 加卡：缺省 pos/rotation → 卡对象落板（220×308、无描边）。
    let (status, body) = send(
        &r,
        "POST",
        &format!("/api/v1/boards/{id}/cards"),
        Some(&format!(r#"{{"card_id":"{card_id}"}}"#)),
    );
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["object_count"], 1);
    let obj = &body["data"]["objects"][0];
    assert_eq!(obj["kind"], "card");
    assert_eq!(obj["card_id"], card_id.as_str());
    assert_eq!(obj["size"]["w"], 220.0);
    assert_eq!(obj["size"]["h"], 308.0);
    assert_eq!(obj["rotation"], 0.0);

    // 带落点与旋转：原样落对象。
    let (status, body) = send(
        &r,
        "POST",
        &format!("/api/v1/boards/{id}/cards"),
        Some(&format!(
            r#"{{"card_id":"{card_id}","pos":{{"x":120.5,"y":80.25}},"rotation":15.0}}"#
        )),
    );
    // 同一张卡第二次 = 409（产品 66：同一块板同一张卡不重复）。
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    expect_error(
        StatusCode::CONFLICT,
        "rule_rejected",
        (status, body),
        "重复加卡",
    );

    // 换一张不重复的卡带 pos/rotation → 2 个对象，字段原样。
    let (status, body) = send(
        &r,
        "POST",
        &format!("/api/v1/boards/{id}/cards"),
        Some(&format!(
            r#"{{"card_id":"{other}","pos":{{"x":120.5,"y":80.25}},"rotation":15.0}}"#
        )),
    );
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["object_count"], 2);
    let obj = &body["data"]["objects"][1];
    assert_eq!(obj["pos"]["x"], 120.5);
    assert_eq!(obj["rotation"], 15.0);

    // 卡不存在 404；板不存在 404；未知字段 400。
    let (status, _) = send(
        &r,
        "POST",
        &format!("/api/v1/boards/{id}/cards"),
        Some(r#"{"card_id":"no_such_card"}"#),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &r,
        "POST",
        "/api/v1/boards/nope/cards",
        Some(&format!(r#"{{"card_id":"{card_id}"}}"#)),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &r,
        "POST",
        &format!("/api/v1/boards/{id}/cards"),
        Some(&format!(r#"{{"card_id":"{card_id}","size":{{"w":1}}}}"#)),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn boards_assets_upload_and_dedup() {
    let (st, dir) = state_with_store("boards_asset");
    let r = router(st);
    let board = create_board(&r);
    let id = board["id"].as_str().expect("id").to_owned();
    let png = one_px_png();

    // 上传：内容嗅探 ext + sha256 + 落盘登记。
    let (status, body) = send_bytes(
        &r,
        "POST",
        &format!("/api/v1/boards/{id}/assets"),
        "image/png",
        png.clone(),
    );
    assert_eq!(status, StatusCode::OK, "{body}");
    let sha = body["sha256"].as_str().expect("sha256").to_owned();
    assert_eq!(sha, kz_core::sha256_hex(&png), "sha256 = 内容指纹");
    assert_eq!(body["ext"], "png");
    assert_eq!(body["byte_len"], png.len() as u64);
    assert_eq!(body["new_entry"], true);
    // 文件 = images/<boardId>/<sha>.<ext>，字节原样（落盘即界面可渲染的同一份）。
    let file = dir.join("images").join(&id).join(format!("{sha}.png"));
    assert!(file.exists(), "图片应落盘：{}", file.display());
    assert_eq!(std::fs::read(&file).unwrap(), png);

    // 同内容再传 = 板内去重（不重复登记行，幂等落盘）。
    let (status, body) = send_bytes(
        &r,
        "POST",
        &format!("/api/v1/boards/{id}/assets"),
        "image/png",
        png.clone(),
    );
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["new_entry"], false);

    // 非图片字节 → 400 统一错误体；板不存在 → 404。
    let (status, body) = send_bytes(
        &r,
        "POST",
        &format!("/api/v1/boards/{id}/assets"),
        "image/png",
        b"not an image".to_vec(),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["error"]["code"], "bad_request");
    let (status, _) = send_bytes(&r, "POST", "/api/v1/boards/nope/assets", "image/png", png);
    assert_eq!(status, StatusCode::NOT_FOUND);

    std::fs::remove_dir_all(&dir).ok();
}

/// T61 验收主线（接口面）：白板软删进回收站（条目带 kind=board、与卡组条目并排）
/// → 恢复回原处（软删期图片文件不丢——修正口径）→ 再删 → 彻底删除（图片目录三清）。
#[test]
fn boards_trash_flow_restore_and_purge() {
    let (st, dir) = state_with_store("boards_trash5");
    let r = router(st);
    let board = create_board(&r);
    let id = board["id"].as_str().expect("id").to_owned();
    // 先落一张图（软删期文件必须保留——恢复后图片不丢）。
    let png = one_px_png();
    let (status, asset) = send_bytes(
        &r,
        "POST",
        &format!("/api/v1/boards/{id}/assets"),
        "image/png",
        png.clone(),
    );
    assert_eq!(status, StatusCode::OK, "{asset}");
    let sha = asset["sha256"].as_str().expect("sha256").to_owned();
    let img_file = dir.join("images").join(&id).join(format!("{sha}.png"));
    assert!(img_file.exists());

    // 卡组条目同场（回收站混类并排）。
    let deck = create_deck(&r, "苏联", "美国");

    // 软删白板 + 卡组 → 回收站两类条目都在。
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/boards/{id}"), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(
        &r,
        "DELETE",
        &format!("/api/v1/decks/{}", deck["id"].as_str().unwrap()),
        None,
    );
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, trash) = send(&r, "GET", "/api/v1/trash", None);
    assert_eq!(status, StatusCode::OK, "{trash}");
    assert_eq!(trash["total"], 2);
    let kinds: Vec<&str> = trash["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|e| e["kind"].as_str().expect("kind"))
        .collect();
    assert!(kinds.contains(&"board"), "白板条目 kind=board：{kinds:?}");
    assert!(kinds.contains(&"deck"));
    // 修正口径：软删不动图片文件。
    assert!(img_file.exists(), "软删不该清图片文件");

    // 恢复 → 白板回列表（title 不变），trash 少一条；图片文件还在。
    let (status, body) = send(&r, "POST", &format!("/api/v1/trash/{id}/restore"), None);
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["id"], id.as_str());
    let (status, got) = send(&r, "GET", &format!("/api/v1/boards/{id}"), None);
    assert_eq!(status, StatusCode::OK, "恢复后应可查：{got}");
    assert_eq!(got["title"], board["title"]);
    assert_eq!(
        got["sort_order"], board["sort_order"],
        "sort_order 保持原值"
    );
    assert!(img_file.exists());
    // 恢复卡组条目（id 与白板不同域，直接按列表取）。
    let deck_id = deck["id"].as_str().unwrap().to_owned();
    let (status, _) = send(
        &r,
        "POST",
        &format!("/api/v1/trash/{deck_id}/restore"),
        None,
    );
    assert_eq!(status, StatusCode::OK);
    let (_, trash) = send(&r, "GET", "/api/v1/trash", None);
    assert_eq!(trash["total"], 0);

    // 再删 → 彻底删除：板 404、board_assets 清、图片目录整删。
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/boards/{id}"), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/trash/{id}"), None);
    assert_eq!(status, StatusCode::OK);
    let (status, _) = send(&r, "GET", &format!("/api/v1/boards/{id}"), None);
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        !dir.join("images").join(&id).exists(),
        "purge 应整删该板图片目录"
    );
    // 恢复/彻底删除不存在的条目 = 404。
    let (status, _) = send(&r, "POST", &format!("/api/v1/trash/{id}/restore"), None);
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/trash/{id}"), None);
    assert_eq!(status, StatusCode::NOT_FOUND);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn boards_export_json_default_and_errors() {
    let (st, dir) = state_with_store("boards_export");
    let r = router(st);
    let board = create_board(&r);
    let id = board["id"].as_str().expect("id").to_owned();

    // 缺省 = json：content 可解析回 BoardData 形状。
    let (status, body) = send(&r, "GET", &format!("/api/v1/boards/{id}/export"), None);
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["format"], "json");
    let content = body["content"].as_str().expect("content");
    let data: Value = serde_json::from_str(content).expect("content 应是 JSON");
    assert_eq!(data["version"], 1);

    // 未知 format = 400；板不存在 = 404。
    let (status, _) = get(&r, &format!("/api/v1/boards/{id}/export?format=svg"));
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = get(&r, "/api/v1/boards/nope/export");
    assert_eq!(status, StatusCode::NOT_FOUND);

    std::fs::remove_dir_all(&dir).ok();
}

/// png 未接卡图资源 = 503 image_unavailable（决策 #136 放开后的能力分支；
/// 旧形态恒 501 作废）。
#[test]
fn boards_export_png_unavailable_is_503() {
    let (st, dir) = state_with_store("boards_export_png_na");
    let r = router(st);
    let board = create_board(&r);
    let id = board["id"].as_str().expect("id").to_owned();
    let (status, body) = get(&r, &format!("/api/v1/boards/{id}/export?format=png"));
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    expect_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "image_unavailable",
        (status, body),
        "png 导出",
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// png 空白板 = 409 rule_rejected（资源接了但内容不可导出，旧版同文案）。
#[test]
fn boards_export_png_empty_board_409() {
    let r = router(state_with_images("boards_export_png_empty"));
    let board = create_board(&r);
    let id = board["id"].as_str().expect("id").to_owned();
    let (status, body) = get(&r, &format!("/api/v1/boards/{id}/export?format=png"));
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    expect_error(
        StatusCode::CONFLICT,
        "rule_rejected",
        (status, body),
        "png 导出（空白板）",
    );
}

/// png 非空板 = 200 + image/png + PNG 魔数 + RFC 5987 文件名（决策 #136）：
/// 渲染与实机同一份 kz-sw 白板离屏实现（加卡 → bbox 220×308 + 40×2 留白）。
#[test]
fn boards_export_png_renders_image() {
    let r = router(state_with_images("boards_export_png_ok"));
    let board = create_board(&r);
    let id = board["id"].as_str().expect("id").to_owned();
    let (status, body) = send(
        &r,
        "POST",
        &format!("/api/v1/boards/{id}/cards"),
        Some(r#"{"card_id":"war_production"}"#),
    );
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["object_count"], 1);

    let uri = format!("/api/v1/boards/{id}/export?format=png");
    let res = rt().block_on(async {
        r.clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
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
    assert!(cd.contains(".png"), "{cd}");
    let bytes = rt()
        .block_on(async { axum::body::to_bytes(res.into_body(), 64 * 1024 * 1024).await })
        .expect("响应体读取");
    assert!(
        bytes.starts_with(&[0x89, b'P', b'N', b'G']),
        "PNG 魔数，实测前 4 字节 {:?}",
        &bytes[..4.min(bytes.len())]
    );
    // 尺寸 = 卡对象默认落板 220×308 + 40×2 留白 = 300×388（PNG IHDR 宽高）。
    let img = image::load_from_memory(&bytes).expect("PNG 解码");
    assert_eq!(
        (img.width(), img.height()),
        (300, 388),
        "尺寸 = bbox + 40×2"
    );
}

#[test]
fn openapi_contains_fifth_book() {
    let r = router(state());
    let (_, doc) = get(&r, "/api/v1/openapi.json");
    for p in [
        "/api/v1/boards",
        "/api/v1/boards/{id}",
        "/api/v1/boards/{id}/cards",
        "/api/v1/boards/{id}/assets",
        "/api/v1/boards/{id}/export",
    ] {
        assert!(doc["paths"].get(p).is_some(), "openapi 缺第 5 册路径 {p}");
    }
    for s in [
        "BoardDto",
        "BoardListResponse",
        "CreateBoardRequest",
        "PutBoardRequest",
        "AddBoardCardRequest",
        "BoardAssetDto",
    ] {
        assert!(
            doc["components"]["schemas"].get(s).is_some(),
            "缺 schema {s}"
        );
    }
}

// ── 第 6 册（T71）：数据分析 compute / cancel / state ──────────────────────

/// 轮询任务直到离开 running（deadline ≈30s；轻输入 debug 毫秒级、重输入秒级）。
fn poll_task(r: &axum::Router, task_id: u64) -> (StatusCode, Value) {
    for _ in 0..600 {
        let (status, body) = send(r, "GET", &format!("/api/v1/analysis/tasks/{task_id}"), None);
        assert_eq!(status, StatusCode::OK, "{body}");
        if body["status"] != "running" {
            return (status, body);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    panic!("任务 {task_id} 30s 内没算完");
}

/// 建一套苏联/美国卡组并按列表加 n 张可构筑苏联卡，返回 (deck_id, 卡 id 列表)。
fn deck_with_cards(r: &axum::Router, n: usize) -> (String, Vec<String>) {
    let deck = create_deck(r, "苏联", "美国");
    let deck_id = deck["id"].as_str().expect("deck id").to_owned();
    let list = get_list(r, &format!("?nations=苏联&pools=可构筑&limit={n}"));
    let ids: Vec<String> = list["items"]
        .as_array()
        .expect("列表")
        .iter()
        .map(|c| c["id"].as_str().expect("卡 id").to_owned())
        .take(n)
        .collect();
    assert_eq!(ids.len(), n, "语料里苏联可构筑卡应 ≥ {n}");
    for card_id in &ids {
        let (status, body) = send(
            r,
            "POST",
            &format!("/api/v1/decks/{deck_id}/cards"),
            Some(&format!(r#"{{"card_id":"{card_id}"}}"#)),
        );
        assert_eq!(status, StatusCode::OK, "{card_id} → {body}");
    }
    (deck_id, ids)
}

#[test]
fn analysis_compute_task_lifecycle() {
    let (st, dir) = state_with_store("an_life");
    let r = router(st);
    let (deck_id, ids) = deck_with_cards(&r, 2);

    // 受理：202 + running + task_id 单调。
    let body = format!(
        r#"{{"deck_id":"{deck_id}","targets":[{{"card_id":"{}"}},{{"card_id":"{}","y":2,"c":2}}]}}"#,
        ids[0], ids[1]
    );
    let (status, task) = send(&r, "POST", "/api/v1/analysis/compute", Some(&body));
    assert_eq!(status, StatusCode::ACCEPTED, "{task}");
    assert_eq!(task["status"], "running");
    let task_id = task["task_id"].as_u64().expect("task_id");
    assert!(task_id >= 1);

    // 轮询 → done：全量契约面（m / targets / params 回显 / kpi / series / warnings）。
    let (_, done) = poll_task(&r, task_id);
    assert_eq!(done["status"], "done");
    let ms = done["elapsed_ms"].as_f64().expect("elapsed_ms");
    assert!(ms >= 0.0);
    let result = &done["result"];
    assert_eq!(
        result["m"], 3,
        "m = 卡表 2 张 + 总部 1（totalWithHq 缺省口径）"
    );
    assert_eq!(result["y"], 3, "y = 1 + 2（第二目标显式 y=2）");
    assert!(result["targets"][0]["label"].is_string(), "{result}");
    assert_eq!(result["targets"][0]["y"], 1, "y 缺省 = 卡表张数");
    assert_eq!(result["targets"][1]["c"], 2);
    assert_eq!(result["params"]["tstar"], 4, "参数缺省 = 引擎默认 t*");
    assert_eq!(result["params"]["primary"], "first");
    let s_tstar = result["kpi"]["first"]["s_tstar"].as_f64().expect("s_tstar");
    assert!((0.0..=1.0).contains(&s_tstar), "S_t* 应是概率：{s_tstar}");
    let s_len = result["series"]["first"]["s"]
        .as_array()
        .expect("S 序列")
        .len();
    assert!(s_len > 0, "先手 S 序列非空");
    assert_eq!(
        result["series"]["second"]["s"]
            .as_array()
            .expect("S 序列")
            .len(),
        s_len,
        "两手序列同长（同 z_d 生成）"
    );
    assert!(result["warnings"].is_array(), "warnings 契约面恒为数组");
    assert!(result["hands"]["first"].is_array() && result["margins"]["first"].is_object());
    assert_eq!(result["retrieval"]["enabled"], false, "未启用检索");
    assert!(result["routes"].is_null(), "未启用多路线 = null");

    // done 后重轮询稳定（结果驻留任务表）；未知任务 = 404 统一错误体。
    let (_, again) = send(
        &r,
        "GET",
        &format!("/api/v1/analysis/tasks/{task_id}"),
        None,
    );
    assert_eq!(again["status"], "done");
    assert_eq!(again["result"], *result);
    let (status, body) = send(&r, "GET", "/api/v1/analysis/tasks/999", None);
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"]["code"], "not_found");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn analysis_compute_rejects_bad_input() {
    let (st, dir) = state_with_store("an_bad");
    let r = router(st);
    let (deck_id, ids) = deck_with_cards(&r, 1);

    // 卡组不存在 = 404；目标不在卡表 = 400；未知字段 = 400；strategy 未知值 = 400。
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/analysis/compute",
        Some(r#"{"deck_id":"nope","targets":[]}"#),
    );
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/analysis/compute",
        Some(&format!(
            r#"{{"deck_id":"{deck_id}","targets":[{{"card_id":"not_in_deck"}}]}}"#
        )),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(
        body["error"]["message"]
            .as_str()
            .unwrap()
            .contains("不在卡组"),
        "{body}"
    );
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/analysis/compute",
        Some(&format!(
            r#"{{"deck_id":"{deck_id}","targets":[{{"card_id":"{}"}}],"parm":1}}"#,
            ids[0]
        )),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST, "未知字段 {body}");
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/analysis/compute",
        Some(&format!(
            r#"{{"deck_id":"{deck_id}","targets":[{{"card_id":"{}"}}],"params":{{"strategy":"fastest"}}}}"#,
            ids[0]
        )),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST, "strategy 未知值 {body}");

    // 空目标也受理（任务内失败——引擎 NoTargets 落 failed + 中文原因）。
    let (status, task) = send(
        &r,
        "POST",
        "/api/v1/analysis/compute",
        Some(&format!(r#"{{"deck_id":"{deck_id}","targets":[]}}"#)),
    );
    assert_eq!(status, StatusCode::ACCEPTED, "{task}");
    let tid = task["task_id"].as_u64().expect("task_id");
    let (_, done) = poll_task(&r, tid);
    assert_eq!(done["status"], "failed");
    assert!(
        done["error"].as_str().unwrap().contains("目标"),
        "失败内文 = 引擎中文原因：{}",
        done["error"]
    );
    assert!(done["result"].is_null());

    // 非 JSON 请求体 = 415；没接用户库 = 503（只读装配）；任务表按装配隔离。
    let (status, body) = send_ct(
        &r,
        "POST",
        "/api/v1/analysis/compute",
        Some("text/plain"),
        "x",
    );
    assert_eq!(status, StatusCode::UNSUPPORTED_MEDIA_TYPE, "{body}");
    let r2 = router(state());
    let (status, body) = send(
        &r2,
        "POST",
        "/api/v1/analysis/compute",
        Some(r#"{"deck_id":"d","targets":[]}"#),
    );
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(body["error"]["code"], "store_unavailable");
    let (status, _) = send(&r2, "GET", "/api/v1/analysis/state/d", None);
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let (status, _) = send(&r2, "GET", "/api/v1/analysis/tasks/1", None);
    assert_eq!(status, StatusCode::NOT_FOUND);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn analysis_cancel_discards_result() {
    let (st, dir) = state_with_store("an_cancel");
    let r = router(st);
    // 重输入窗口（T70 探针标定：12 种 y=3 debug ≈3s）——提交后立刻取消。
    let (deck_id, ids) = deck_with_cards(&r, 12);
    let targets: Vec<String> = ids
        .iter()
        .map(|id| format!(r#"{{"card_id":"{id}","y":3}}"#))
        .collect();
    let body = format!(
        r#"{{"deck_id":"{deck_id}","targets":[{}]}}"#,
        targets.join(",")
    );
    // 机器太快（重输入也在取消前算完）时重试：最多 3 次提交+取消。
    let mut cancelled = false;
    let mut task_id = 0;
    for attempt in 0..3 {
        let (status, task) = send(&r, "POST", "/api/v1/analysis/compute", Some(&body));
        assert_eq!(status, StatusCode::ACCEPTED, "{task}");
        task_id = task["task_id"].as_u64().expect("task_id");
        let (_, c) = send(
            &r,
            "POST",
            "/api/v1/analysis/cancel",
            Some(&format!(r#"{{"task_id":{task_id}}}"#)),
        );
        assert_eq!(c["task_id"], task_id, "{c}");
        match c["status"].as_str() {
            Some("cancelled") => {
                cancelled = true;
                break;
            }
            Some("done") if attempt < 2 => continue, // 太快，再试一次
            other => panic!("第 {attempt} 次取消回实况 {other:?}"),
        }
    }
    assert!(cancelled, "重输入窗口内取消应命中 cancelled");

    // 取消后结果永不采纳：轮询跨过在途线程自然跑完（≈3s）仍是 cancelled、无 result。
    let (_, body) = poll_task(&r, task_id);
    assert_eq!(body["status"], "cancelled");
    assert!(body["result"].is_null(), "取消的任务不得回结果：{body}");
    assert!(body["elapsed_ms"].is_null());
    std::thread::sleep(std::time::Duration::from_millis(500));
    let (_, body) = send(
        &r,
        "GET",
        &format!("/api/v1/analysis/tasks/{task_id}"),
        None,
    );
    assert_eq!(body["status"], "cancelled", "回包不得翻写已取消状态");

    // 已终结任务再取消 = 回当前实况（done），不是错误；结果不受影响。
    let small = format!(
        r#"{{"deck_id":"{deck_id}","targets":[{{"card_id":"{}"}}]}}"#,
        ids[0]
    );
    let (_, task) = send(&r, "POST", "/api/v1/analysis/compute", Some(&small));
    let tid = task["task_id"].as_u64().expect("task_id");
    let (_, done) = poll_task(&r, tid);
    assert_eq!(done["status"], "done");
    let (_, c) = send(
        &r,
        "POST",
        "/api/v1/analysis/cancel",
        Some(&format!(r#"{{"task_id":{tid}}}"#)),
    );
    assert_eq!(c["status"], "done", "已算完的任务取消回实况");
    let (_, again) = send(&r, "GET", &format!("/api/v1/analysis/tasks/{tid}"), None);
    assert_eq!(again["status"], "done", "取消不动已 done 的结果");
    // 未知任务取消 = 404。
    let (status, _) = send(
        &r,
        "POST",
        "/api/v1/analysis/cancel",
        Some(r#"{"task_id":424242}"#),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn analysis_state_roundtrip() {
    let (st, dir) = state_with_store("an_state");
    let r = router(st);
    let (deck_id, ids) = deck_with_cards(&r, 2);

    // 缺档 = 404；卡组不存在 = 404。
    let (status, body) = send(
        &r,
        "GET",
        &format!("/api/v1/analysis/state/{deck_id}"),
        None,
    );
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    assert_eq!(body["error"]["code"], "not_found");
    let (status, _) = send(&r, "GET", "/api/v1/analysis/state/nope", None);
    assert_eq!(status, StatusCode::NOT_FOUND);

    // PUT（界面存档同形）→ 200 回显；GET 一致；updated_at 有值。
    let put_body = format!(
        r#"{{"version":1,
            "params":{{"tstar":6,"q":0.8,"strategy":"old","primary":"second","retrieval_enabled":true,"ts":3,"j":0}},
            "targets":[{{"card_id":"{}","y":2,"c":2}},{{"card_id":"{}"}}],
            "routes_n":2}}"#,
        ids[0], ids[1]
    );
    let (status, saved) = send(
        &r,
        "PUT",
        &format!("/api/v1/analysis/state/{deck_id}"),
        Some(&put_body),
    );
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["deck_id"], deck_id.as_str());
    assert_eq!(saved["state"]["version"], 1);
    assert_eq!(saved["state"]["params"]["tstar"], 6);
    assert_eq!(saved["state"]["routes_n"], 2);
    assert_eq!(saved["state"]["targets"][0]["y"], 2, "显式 y 原样落档");
    assert!(
        saved["state"]["targets"][1]["y"].as_u64().is_some(),
        "y 缺省补卡表张数（落具体值，不出 null）：{}",
        saved["state"]["targets"][1]
    );
    assert!(saved["updated_at"].as_str().is_some_and(|s| !s.is_empty()));
    let (status, got) = send(
        &r,
        "GET",
        &format!("/api/v1/analysis/state/{deck_id}"),
        None,
    );
    assert_eq!(status, StatusCode::OK);
    assert_eq!(got, saved, "GET 与 PUT 回体一致");

    // 覆盖写：params 换值 → GET 跟随；省略 targets / routes_n = 最小存档缺省。
    let (status, saved2) = send(
        &r,
        "PUT",
        &format!("/api/v1/analysis/state/{deck_id}"),
        Some(r#"{"params":{"tstar":9}}"#),
    );
    assert_eq!(status, StatusCode::OK, "{saved2}");
    assert_eq!(saved2["state"]["params"]["tstar"], 9);
    assert!(
        saved2["state"]["params"]["q"].is_null(),
        "未给的键不落档（GUI 读侧 serde 缺省补齐）"
    );
    assert!(
        saved2["state"]["targets"]
            .as_array()
            .expect("targets")
            .is_empty(),
        "省略 targets = 无目标"
    );
    assert_eq!(saved2["state"]["routes_n"], 1, "routes_n 缺省 1");

    // 形状校验：version ≠1 / routes_n 越界 / 未知字段 / params 未知键 / 目标不在卡表 = 400。
    for (what, body) in [
        ("version", r#"{"version":2,"params":{}}"#),
        ("routes_n", r#"{"params":{},"routes_n":9}"#),
        ("未知字段", r#"{"params":{},"extra":1}"#),
        ("params 未知键", r#"{"params":{"tstarx":4}}"#),
    ] {
        let (status, e) = send(
            &r,
            "PUT",
            &format!("/api/v1/analysis/state/{deck_id}"),
            Some(body),
        );
        assert_eq!(status, StatusCode::BAD_REQUEST, "{what} → {e}");
        assert_eq!(e["error"]["code"], "bad_request", "{what}");
    }
    let (status, e) = send(
        &r,
        "PUT",
        &format!("/api/v1/analysis/state/{deck_id}"),
        Some(r#"{"params":{},"targets":[{"card_id":"ghost"}]}"#),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST, "{e}");

    // 卡组不存在 PUT = 404；DELETE（清空导入同语义）→ 204 → GET 404；再删幂等 204。
    let (status, _) = send(
        &r,
        "PUT",
        "/api/v1/analysis/state/nope",
        Some(r#"{"params":{}}"#),
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &r,
        "DELETE",
        &format!("/api/v1/analysis/state/{deck_id}"),
        None,
    );
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(
        &r,
        "GET",
        &format!("/api/v1/analysis/state/{deck_id}"),
        None,
    );
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = send(
        &r,
        "DELETE",
        &format!("/api/v1/analysis/state/{deck_id}"),
        None,
    );
    assert_eq!(status, StatusCode::NO_CONTENT, "幂等删行");
    let (status, _) = send(&r, "DELETE", "/api/v1/analysis/state/nope", None);
    assert_eq!(status, StatusCode::NOT_FOUND);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn openapi_contains_sixth_book() {
    let r = router(state());
    let (_, doc) = get(&r, "/api/v1/openapi.json");
    for p in [
        "/api/v1/analysis/compute",
        "/api/v1/analysis/tasks/{task_id}",
        "/api/v1/analysis/cancel",
        "/api/v1/analysis/state/{deck_id}",
    ] {
        assert!(doc["paths"].get(p).is_some(), "openapi 缺第 6 册路径 {p}");
    }
    for s in [
        "AnalysisParamsDto",
        "AnalysisTargetDto",
        "ComputeRequest",
        "TaskDto",
        "TaskStatusDto",
        "CancelRequest",
        "PutStateRequest",
        "AnalysisStateDto",
    ] {
        assert!(
            doc["components"]["schemas"].get(s).is_some(),
            "缺 schema {s}"
        );
    }
}

// ── 第 7 册（T81）：DIY 卡 / 发号 / 版本 / 模板 / zip 包 / meta ───────────────

/// 测试用 base64 编码器（严格标准字母表——kz-core / kz-store 解码器的反方向；
/// 生产无编码需求，仅测试构造 import 请求体）。
fn b64(bytes: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        let pad = 3 - chunk.len();
        let chars: String = (0..4 - pad)
            .map(|i| T[((n >> (18 - i * 6)) & 63) as usize] as char)
            .collect();
        out.push_str(&chars);
        for _ in 0..pad {
            out.push('=');
        }
    }
    out
}

/// 最小 DIY 卡请求体（fix-B6b-2 任务 3 起 HTTP 入口必填集 = `name` + `template`；
/// 其余字段 `DiyCardFull` serde `default` 补齐）。
fn diy_card_body(name: &str) -> String {
    format!(r#"{{"card":{{"name":"{name}","template":"unit"}}}}"#)
}

#[test]
fn diy_cards_crud_versions_revert_trash() {
    let (st, dir) = state_with_store("diy-crud");
    let r = router(st);

    // POST 新卡：201 + 自动发 16 位码。
    let (status, created) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(&diy_card_body("契约卡")),
    );
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let code = created["card"]["code"].as_str().expect("码").to_owned();
    assert_eq!(code.len(), 16, "自动发号 16 位");
    assert_eq!(created["card"]["name"], "契约卡");
    assert_eq!(created["card"]["rarity"], "普通", "默认拍板");
    assert!(
        created["card"].get("created_at").is_none(),
        "store 管理字段不出契约面"
    );

    // POST 带码 = 400（新卡语义，覆盖走 PUT）。
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(r#"{"card":{"name":"带码卡","template":"unit","code":"ABCDEFGH12345678"}}"#),
    );
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "POST 带码",
    );

    // 列表：items = card JSON 同形；GET 详情 = 同一形状。
    let (status, list) = send(&r, "GET", "/api/v1/diy/cards", None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0], created["card"]);
    let (status, detail) = send(&r, "GET", &format!("/api/v1/diy/cards/{code}"), None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(detail["card"], created["card"]);

    // PUT 覆盖：名字 + 数值改动（版本 +1 在历史端点验）。
    let put_body = r#"{"card":{"name":"契约卡改","template":"unit","cost":5}}"#.to_string();
    let (status, updated) = send(
        &r,
        "PUT",
        &format!("/api/v1/diy/cards/{code}"),
        Some(&put_body),
    );
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["card"]["code"], code.as_str(), "PUT 回同一码");
    assert_eq!(updated["card"]["name"], "契约卡改");
    assert_eq!(updated["card"]["cost"], 5);
    // PUT 码与路径不一致 = 400；PUT 不存在的卡 = 404；形状坏 = 400。
    let (status, body) = send(
        &r,
        "PUT",
        "/api/v1/diy/cards/ZZZZZZZZZZZZZZ99",
        Some(r#"{"card":{"name":"幽灵","template":"unit","code":"AAAAAAAAAAAAAAAA"}}"#),
    );
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "PUT 码不一致",
    );
    let (status, body) = send(
        &r,
        "PUT",
        "/api/v1/diy/cards/ZZZZZZZZZZZZZZ99",
        Some(r#"{"card":{"name":"幽灵","template":"unit"}}"#),
    );
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        (status, body),
        "PUT 幽灵码",
    );
    let (status, body) = send(
        &r,
        "PUT",
        &format!("/api/v1/diy/cards/{code}"),
        Some(r#"{"card":"坏形状"}"#),
    );
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "PUT 形状坏",
    );
    // 非 JSON 请求体 = 415；硬校验（空名）= 409 rule_rejected。
    let (status, body) = send_ct(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some("text/plain"),
        "not json",
    );
    expect_error(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported_media_type",
        (status, body),
        "415",
    );
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(r#"{"card":{"name":"  ","template":"unit"}}"#),
    );
    expect_error(
        StatusCode::CONFLICT,
        "rule_rejected",
        (status, body),
        "空名 409",
    );

    // 版本历史：两次保存两条，新在前、带时刻。
    let (status, vs) = send(
        &r,
        "GET",
        &format!("/api/v1/diy/cards/{code}/versions"),
        None,
    );
    assert_eq!(status, StatusCode::OK);
    assert_eq!(vs["total"], 2);
    assert_eq!(vs["items"][0]["version"], 2);
    assert_eq!(vs["items"][1]["version"], 1);
    assert!(
        vs["items"][0]["created_at"].as_str().is_some(),
        "历史带时刻"
    );
    // 版本端点：从未存在的码 = 404。
    let (status, _) = send(
        &r,
        "GET",
        "/api/v1/diy/cards/ZZZZZZZZZZZZZZ99/versions",
        None,
    );
    assert_eq!(status, StatusCode::NOT_FOUND);

    // 回滚 v1 → 新版本 v3；回滚不存在的版本 = 404。
    let (status, reverted) = send(
        &r,
        "POST",
        &format!("/api/v1/diy/cards/{code}/revert"),
        Some(r#"{"version":1}"#),
    );
    assert_eq!(status, StatusCode::OK, "{reverted}");
    assert_eq!(reverted["card"]["name"], "契约卡", "回到 v1 内容");
    let (_status, vs) = send(
        &r,
        "GET",
        &format!("/api/v1/diy/cards/{code}/versions"),
        None,
    );
    assert_eq!(vs["items"][0]["version"], 3, "回滚产生 v3");
    let (status, body) = send(
        &r,
        "POST",
        &format!("/api/v1/diy/cards/{code}/revert"),
        Some(r#"{"version":9}"#),
    );
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        (status, body),
        "回滚 v9",
    );

    // 客户端码收编：未占用 → 采用；再收同码 = 409（码永不复用）。
    let (status, adopted) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(r#"{"card":{"name":"收编卡","template":"unit"},"client_code":"ABCDEFGH12345678"}"#),
    );
    assert_eq!(status, StatusCode::CREATED, "{adopted}");
    assert_eq!(adopted["card"]["code"], "ABCDEFGH12345678");
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(r#"{"card":{"name":"撞码卡","template":"unit"},"client_code":"ABCDEFGH12345678"}"#),
    );
    expect_error(
        StatusCode::CONFLICT,
        "rule_rejected",
        (status, body),
        "撞收编码",
    );

    // 软删：DELETE 204 → 列表消失、deleted=true 过滤视图出现、GET 404。
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/diy/cards/{code}"), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(&r, "GET", &format!("/api/v1/diy/cards/{code}"), None);
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_status, list) = send(&r, "GET", "/api/v1/diy/cards", None);
    assert_eq!(list["total"], 1, "软删后活动列表剩收编卡");
    let (_status, trashed) = send(&r, "GET", "/api/v1/diy/cards?deleted=true", None);
    assert_eq!(trashed["total"], 1);
    assert_eq!(trashed["items"][0]["code"], code.as_str());
    // 二次软删 = 404；未知 deleted 参数 = 400。
    let (status, body) = send(&r, "DELETE", &format!("/api/v1/diy/cards/{code}"), None);
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        (status, body),
        "二次软删",
    );
    let (status, body) = send(&r, "GET", "/api/v1/diy/cards?deleted=maybe", None);
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "deleted 非法",
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn diy_next_code_meta_and_templates() {
    let (st, dir) = state_with_store("diy-code-tpl");
    let r = router(st);

    // 发号：16 位大写字母数字；收编后 next 不再吐同码。
    let (status, next) = send(&r, "GET", "/api/v1/diy/codes/next", None);
    assert_eq!(status, StatusCode::OK, "{next}");
    let code = next["code"].as_str().expect("code").to_owned();
    assert_eq!(code.len(), 16);
    assert!(code
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()));
    let (status, adopted) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(&format!(
            r#"{{"card":{{"name":"占号卡","template":"unit"}},"client_code":"{code}"}}"#
        )),
    );
    assert_eq!(status, StatusCode::CREATED, "预占号可直接收编 {adopted}");
    let (_status, next2) = send(&r, "GET", "/api/v1/diy/codes/next", None);
    assert_ne!(next2["code"], code.as_str(), "已占码不再发");

    // meta：国家表 11 行 + 词条 15 条（界面同源词表）；只读装配也可用（无库依赖）。
    let (status, meta) = send(&r, "GET", "/api/v1/diy/meta", None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(meta["nations"].as_array().map(Vec::len), Some(11));
    assert_eq!(meta["nations"][0]["name"], "德国");
    assert_eq!(meta["keywords"].as_array().map(Vec::len), Some(15));

    // 模板：POST（缺省补齐 + 自动 t 前缀 id）→ 列表 → 空名 409 → 删 → 204 → 404。
    let (status, tpl) = send(
        &r,
        "POST",
        "/api/v1/diy/templates",
        Some(r#"{"template":{"name":"国标一号","kind":"corner"}}"#),
    );
    assert_eq!(status, StatusCode::OK, "{tpl}");
    let tid = tpl["template"]["id"].as_str().expect("预设 id").to_owned();
    assert!(tid.starts_with('t'), "自动 id = t 前缀（store 发号）");
    assert_eq!(tpl["template"]["scale"], 1.0, "缺省 scale");
    let (status, list) = send(&r, "GET", "/api/v1/diy/templates", None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(list["total"], 1);
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/diy/templates",
        Some(r#"{"template":{"name":"  "}}"#),
    );
    expect_error(
        StatusCode::CONFLICT,
        "rule_rejected",
        (status, body),
        "空预设名",
    );
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/diy/templates/{tid}"), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = send(&r, "DELETE", &format!("/api/v1/diy/templates/{tid}"), None);
    expect_error(StatusCode::NOT_FOUND, "not_found", (status, body), "删两次");

    // 只读装配（没接用户库）：用户库端点 503、meta 照常。
    let r2 = router(state());
    let (status, body) = send(&r2, "GET", "/api/v1/diy/cards", None);
    expect_error(
        StatusCode::SERVICE_UNAVAILABLE,
        "store_unavailable",
        (status, body),
        "503",
    );
    let (status, _) = send(&r2, "GET", "/api/v1/diy/meta", None);
    assert_eq!(status, StatusCode::OK, "meta 无库依赖");

    std::fs::remove_dir_all(&dir).ok();
}

/// fix-B2（A2 F2 / A4 F1）：保存入口的图路径字段安全闸——HTTP 直通的脏
/// `imagePath` / `image_rel`（`..` / 反斜杠 / 绝对前缀）一律 409 rule_rejected、
/// 不入库（库行是删除 / 导出读侧越界的源头，闸在 store 保存侧一处收口）；
/// 合法形态照常 200。
#[test]
fn diy_save_rejects_dirty_path_fields() {
    let (st, dir) = state_with_store("diy-dirty-path");
    let r = router(st);
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(r#"{"card":{"name":"脏图卡","template":"unit","imagePath":"..\\secret.png"}}"#),
    );
    expect_error(
        StatusCode::CONFLICT,
        "rule_rejected",
        (status, body),
        "脏 imagePath",
    );
    let (_status, list) = send(&r, "GET", "/api/v1/diy/cards", None);
    assert_eq!(list["total"], 0, "脏路径卡不得入库");
    let (status, body) = send(
        &r,
        "PUT",
        "/api/v1/diy/cards/BBBBBBBBBBBB0001",
        Some(r#"{"card":{"name":"脏图卡","template":"unit","typeImagePath":"diy/../x.png"}}"#),
    );
    expect_error(
        StatusCode::CONFLICT,
        "rule_rejected",
        (status, body),
        "脏 typeImagePath",
    );
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/diy/templates",
        Some(r#"{"template":{"name":"脏预设","kind":"corner","image_rel":"../x.png"}}"#),
    );
    expect_error(
        StatusCode::CONFLICT,
        "rule_rejected",
        (status, body),
        "脏 image_rel",
    );
    let (_status, tpls) = send(&r, "GET", "/api/v1/diy/templates", None);
    assert_eq!(tpls["total"], 0, "脏路径预设不得入库");
    // 合法形态照常。
    let (status, tpl) = send(
        &r,
        "POST",
        "/api/v1/diy/templates",
        Some(
            r#"{"template":{"name":"干净预设","kind":"corner","image_rel":"diy/templates/ok.png"}}"#,
        ),
    );
    assert_eq!(status, StatusCode::OK, "{tpl}");
    std::fs::remove_dir_all(&dir).ok();
}

/// fix-B6b-2 任务 3 / 4（A4 挂账拍板 A）：HTTP 写入口字段闸——卡缺必填字段
/// （`name` + `template`，推定最小集）= 400 逐字段点名；模板未知字段 = 400
/// 逐字段点名（snake_case serde 面之外的拼写也算未知）。既有用例的请求体已按
/// 新规则补 `template`——原「只有 name 也能建卡」正是本次修掉的行为。
#[test]
fn diy_card_and_template_field_gates() {
    let (st, dir) = state_with_store("diy-gates");
    let r = router(st);

    // 卡：缺 template / 缺 name / 全缺 / 字段为 null → 400，错误体点名缺的字段。
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(r#"{"card":{"name":"无模板卡"}}"#),
    );
    let msg = expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "缺 template",
    );
    assert!(msg.contains("template"), "错误体点名：{msg}");
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(r#"{"card":{"template":"unit"}}"#),
    );
    let msg = expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "缺 name",
    );
    assert!(msg.contains("name"), "错误体点名：{msg}");
    let (status, body) = send(&r, "POST", "/api/v1/diy/cards", Some(r#"{"card":{}}"#));
    let msg = expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "全缺",
    );
    assert!(
        msg.contains("name") && msg.contains("template"),
        "两个字段都点名：{msg}"
    );
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(r#"{"card":{"name":"空值卡","template":null}}"#),
    );
    let msg = expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "template = null 视同缺",
    );
    assert!(msg.contains("template"), "{msg}");
    // PUT 同闸（card_model 两端点共用）。
    let (status, created) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(&diy_card_body("过闸卡")),
    );
    assert_eq!(status, StatusCode::CREATED, "{created}");
    let code = created["card"]["code"].as_str().expect("码").to_owned();
    let (status, body) = send(
        &r,
        "PUT",
        &format!("/api/v1/diy/cards/{code}"),
        Some(r#"{"card":{"name":"改名缺模板"}}"#),
    );
    let msg = expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "PUT 缺 template",
    );
    assert!(msg.contains("template"), "{msg}");
    // 必填齐 → 照常 201（其余字段缺省补齐，默认拍板不变）。
    let (_status, list) = send(&r, "GET", "/api/v1/diy/cards", None);
    assert_eq!(list["total"], 1);
    assert_eq!(list["items"][0]["rarity"], "普通", "缺省拍板不受字段闸影响");

    // 模板：未知字段 = 400 点名字段名；camelCase 拼写（不在 snake_case serde 面）也算未知。
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/diy/templates",
        Some(r#"{"template":{"name":"错字段预设","kind":"corner","colour":"red"}}"#),
    );
    let msg = expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "模板未知字段",
    );
    assert!(msg.contains("colour"), "错误体点名未知字段：{msg}");
    let (status, body) = send(
        &r,
        "POST",
        "/api/v1/diy/templates",
        Some(
            r#"{"template":{"name":"驼峰预设","kind":"corner","imageRel":"diy/templates/x.png"}}"#,
        ),
    );
    let msg = expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "驼峰 imageRel 不在 serde 面",
    );
    assert!(msg.contains("imageRel"), "{msg}");
    // 已知字段 → 照常 200（upsert；缺省补齐不变）。
    let (status, tpl) = send(
        &r,
        "POST",
        "/api/v1/diy/templates",
        Some(r#"{"template":{"name":"过闸预设","kind":"corner"}}"#),
    );
    assert_eq!(status, StatusCode::OK, "{tpl}");
    assert_eq!(tpl["template"]["scale"], 1.0, "缺省补齐仍生效");

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn diy_export_import_roundtrip_report() {
    let (st, dir) = state_with_store("diy-pack");
    let r = router(st);
    // 建两卡（一张收编码）+ 一预设 → 导出 zip。
    let (status, c1) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(r#"{"card":{"name":"包内一号","template":"unit"},"client_code":"BBBBBBBBBBBB0001"}"#),
    );
    assert_eq!(status, StatusCode::CREATED, "{c1}");
    let (status, _) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(&diy_card_body("包内二号")),
    );
    assert_eq!(status, StatusCode::CREATED);
    let (status, tpl) = send(
        &r,
        "POST",
        "/api/v1/diy/templates",
        Some(r#"{"template":{"name":"包内预设","kind":"bar"}}"#),
    );
    assert_eq!(status, StatusCode::OK, "{tpl}");

    // 导出：application/zip + Content-Disposition（响应非 JSON，走 get_raw）。
    let res = rt().block_on(async {
        r.clone()
            .oneshot(
                axum::http::Request::builder()
                    .uri("/api/v1/diy/export")
                    .body(Body::empty())
                    .expect("请求构造"),
            )
            .await
            .expect("oneshot")
    });
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["content-type"], "application/zip");
    assert!(
        res.headers()["content-disposition"]
            .to_str()
            .expect("header")
            .contains("karzsland-diy.zip"),
        "attachment 文件名"
    );
    let zip = rt()
        .block_on(async { axum::body::to_bytes(res.into_body(), 32 * 1024 * 1024).await })
        .expect("zip 字节");
    assert!(zip.starts_with(&[0x50, 0x4b]), "PK 头");

    // 导入到第二份装配（全新库）：base64 body → 七字段报告。
    let (st2, dir2) = state_with_store("diy-pack-in");
    let r2 = router(st2);
    let body = format!(r#"{{"zip_base64":"{}"}}"#, b64(&zip));
    let (status, report) = send(&r2, "POST", "/api/v1/diy/import", Some(&body));
    assert_eq!(status, StatusCode::OK, "{report}");
    for key in [
        "imported",
        "mapping",
        "reasons",
        "skipped",
        "templates_imported",
        "template_failures",
        "partial",
    ] {
        assert!(report.get(key).is_some(), "七字段报告缺 {key}");
    }
    assert_eq!(report["imported"], 2);
    assert_eq!(report["templates_imported"], 1);
    assert_eq!(report["partial"], false);
    assert_eq!(
        report["mapping"]["BBBBBBBBBBBB0001"], "BBBBBBBBBBBB0001",
        "未改号保留码也入 mapping（旧版同口径全量）"
    );
    // 导入侧列表 + 模板真的有货。
    let (_status, list) = send(&r2, "GET", "/api/v1/diy/cards", None);
    assert_eq!(list["total"], 2);
    let (_status, tpls) = send(&r2, "GET", "/api/v1/diy/templates", None);
    assert_eq!(tpls["total"], 1);

    // 坏 base64 = 400；坏 zip = 400；非 JSON = 415。
    let (status, body) = send(
        &r2,
        "POST",
        "/api/v1/diy/import",
        Some(r#"{"zip_base64":"AB=C not-base64!!"}"#),
    );
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "坏 base64",
    );
    let (status, body) = send(
        &r2,
        "POST",
        "/api/v1/diy/import",
        Some(&format!(r#"{{"zip_base64":"{}"}}"#, b64(b"not a zip"))),
    );
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        (status, body),
        "坏 zip",
    );
    let (status, body) = send_ct(
        &r2,
        "POST",
        "/api/v1/diy/import",
        Some("application/zip"),
        "raw",
    );
    expect_error(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported_media_type",
        (status, body),
        "415",
    );

    std::fs::remove_dir_all(&dir).ok();
    std::fs::remove_dir_all(&dir2).ok();
}

#[test]
fn diy_trash_entry_restore_and_purge_files() {
    let (st, dir) = state_with_store("diy-trash");
    let r = router(st);
    let (status, c) = send(
        &r,
        "POST",
        "/api/v1/diy/cards",
        Some(&diy_card_body("回收卡")),
    );
    assert_eq!(status, StatusCode::CREATED, "{c}");
    let code = c["card"]["code"].as_str().expect("码").to_owned();
    // 手工放一枚码派生文件（purge 文件清理断言用——真实落盘在界面渲染链，接口侧
    // 只验 store 清理语义）。
    let diy_dir = dir.join("diy");
    std::fs::create_dir_all(&diy_dir).expect("diy 目录");
    let art = diy_dir.join(format!("{code}.png"));
    std::fs::write(&art, b"\x89PNG\r\n\x1a\n").expect("写文件");

    // DELETE（软删）→ trash 出 kind=diy 条目（与卡组 / 白板并排的统一回收站）。
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/diy/cards/{code}"), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, trash) = send(&r, "GET", "/api/v1/trash", None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(trash["total"], 1);
    assert_eq!(trash["items"][0]["kind"], "diy", "kind 扩 DIY");
    assert_eq!(trash["items"][0]["name"], "回收卡");
    let tid = trash["items"][0]["id"]
        .as_str()
        .expect("条目 id")
        .to_owned();
    assert_eq!(tid, code, "DIY 条目 id = 卡码");

    // 恢复：卡回活动列表 + trash 清空 + 文件不动（软删期文件保留，boards 同口径）。
    let (status, back) = send(&r, "POST", &format!("/api/v1/trash/{tid}/restore"), None);
    assert_eq!(status, StatusCode::OK, "{back}");
    assert_eq!(back["name"], "回收卡");
    let (_status, list) = send(&r, "GET", "/api/v1/diy/cards", None);
    assert_eq!(list["total"], 1, "恢复回活动列表");
    assert!(art.exists(), "恢复 / 软删不动文件");

    // 再软删 → 彻底删除：trash 清 + 卡全清 + 码派生文件清。
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/diy/cards/{code}"), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/trash/{tid}"), None);
    assert_eq!(status, StatusCode::OK);
    let (_status, trash) = send(&r, "GET", "/api/v1/trash", None);
    assert_eq!(trash["total"], 0, "trash 行删");
    let (status, _) = send(&r, "GET", &format!("/api/v1/diy/cards/{code}"), None);
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(!art.exists(), "purge 清码派生文件");
    // 未知回收站条目：恢复 / 彻底删除 404。
    let (status, body) = send(&r, "POST", "/api/v1/trash/nope/restore", None);
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        (status, body),
        "恢复未知条目",
    );
    let (status, body) = send(&r, "DELETE", "/api/v1/trash/nope", None);
    expect_error(
        StatusCode::NOT_FOUND,
        "not_found",
        (status, body),
        "purge 未知条目",
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn openapi_contains_seventh_book() {
    let r = router(state());
    let (_, doc) = get(&r, "/api/v1/openapi.json");
    for p in [
        "/api/v1/diy/cards",
        "/api/v1/diy/cards/{id}",
        "/api/v1/diy/cards/{id}/versions",
        "/api/v1/diy/cards/{id}/revert",
        "/api/v1/diy/codes/next",
        "/api/v1/diy/templates",
        "/api/v1/diy/templates/{id}",
        "/api/v1/diy/import",
        "/api/v1/diy/export",
        "/api/v1/diy/meta",
    ] {
        assert!(doc["paths"].get(p).is_some(), "openapi 缺第 7 册路径 {p}");
    }
    for s in [
        "DiyCardResponse",
        "DiyCardListResponse",
        "SaveDiyCardRequest",
        "PutDiyCardRequest",
        "DiyVersionDto",
        "DiyVersionListResponse",
        "RevertDiyCardRequest",
        "DiyNextCodeResponse",
        "DiyTemplateDto",
        "DiyTemplateListResponse",
        "PutDiyTemplateRequest",
        "DiyImportRequest",
        "DiySkippedDto",
        "DiyImportReportDto",
        "DiyMetaResponse",
    ] {
        assert!(
            doc["components"]["schemas"].get(s).is_some(),
            "缺 schema {s}"
        );
    }
}

// ── 第 8 册（T85）：备份 / 恢复 / 数据信息 + decks caps 对齐 ───────────────────

#[test]
fn decks_create_mode_and_caps() {
    let (st, dir) = state_with_store("caps");
    let r = router(st);
    // DIY 模式带 caps 创建 → 逐字段读回（T82b 对齐：三参随卡组存档）。
    let (status, diy) = send(
        &r,
        "POST",
        "/api/v1/decks",
        Some(
            r#"{"main_nation":"苏联","ally_nation":"美国","mode":"diy","main_cap":30,"ally_cap":10,"ally_gold_allowed":true}"#,
        ),
    );
    assert_eq!(status, StatusCode::CREATED, "{diy}");
    assert_eq!(diy["mode"], "diy");
    assert_eq!(diy["main_cap"], 30);
    assert_eq!(diy["ally_cap"], 10);
    assert_eq!(diy["ally_gold_allowed"], true);
    // DIY 默认名与界面同一套 store 规则（全库全局号）。
    assert_eq!(diy["name"], "苏联DIY卡组 1");
    // caps 夹取 0..=40（旧库 decks.py:321 口径）。
    let (status, clamped) = send(
        &r,
        "POST",
        "/api/v1/decks",
        Some(
            r#"{"main_nation":"英国","ally_nation":"日本","mode":"diy","main_cap":99,"ally_cap":0}"#,
        ),
    );
    assert_eq!(status, StatusCode::CREATED, "{clamped}");
    assert_eq!(clamped["main_cap"], 40);
    assert_eq!(clamped["ally_cap"], 0);
    assert_eq!(
        clamped["name"], "英国DIY卡组 2",
        "DIY 号 = 全库全局递增（界面同规）"
    );
    // DIY 缺省 caps → None（kz-store 既有口径；kz-core 读侧回落 28/12/禁金）。
    let (status, bare) = send(
        &r,
        "POST",
        "/api/v1/decks",
        Some(r#"{"main_nation":"英国","ally_nation":"日本","mode":"diy"}"#),
    );
    assert_eq!(status, StatusCode::CREATED, "{bare}");
    assert!(bare["main_cap"].is_null() && bare["ally_cap"].is_null());
    assert!(
        bare["ally_gold_allowed"].is_null(),
        "缺省存 None，读侧 unwrap_or(false)"
    );
    assert_eq!(bare["name"], "英国DIY卡组 3");
    // 官方模式带 caps → 忽略（恒 None，#30 固定规则）。
    let (status, official) = send(
        &r,
        "POST",
        "/api/v1/decks",
        Some(
            r#"{"main_nation":"苏联","ally_nation":"美国","main_cap":20,"ally_cap":20,"ally_gold_allowed":true}"#,
        ),
    );
    assert_eq!(status, StatusCode::CREATED, "{official}");
    assert_eq!(official["mode"], "official");
    assert_eq!(official["name"], "苏联卡组 1");
    assert!(official["main_cap"].is_null());
    assert!(official["ally_cap"].is_null());
    assert!(official["ally_gold_allowed"].is_null());
    // 坏模式 / 负数 caps = 400。
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        send(
            &r,
            "POST",
            "/api/v1/decks",
            Some(r#"{"main_nation":"苏联","ally_nation":"美国","mode":"standard"}"#),
        ),
        "未知 mode",
    );
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        send(
            &r,
            "POST",
            "/api/v1/decks",
            Some(r#"{"main_nation":"苏联","ally_nation":"美国","mode":"diy","main_cap":-1}"#),
        ),
        "负数 caps",
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn backups_flow_list_create_restore() {
    let (st, dir) = state_with_store("backups_flow");
    let r = router(st);
    // 空目录 = 空列表（200，非 404/500）。
    let (status, list) = send(&r, "GET", "/api/v1/backups", None);
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["total"], 0);
    assert_eq!(list["items"].as_array().map(Vec::len), Some(0));

    // 手动创建：无正文 → 201（体可选）；形状 = created + removed。
    let (status, first) = send(&r, "POST", "/api/v1/backups", None);
    assert_eq!(status, StatusCode::CREATED, "{first}");
    assert!(first["created"]["name"]
        .as_str()
        .is_some_and(|n| n.starts_with("manual-") && n.ends_with(".db")));
    assert_eq!(first["created"]["kind"], "manual");
    assert_eq!(first["removed"].as_array().map(Vec::len), Some(0));
    let name1 = first["created"]["name"].as_str().unwrap().to_owned();
    assert!(first["created"]["modified"].as_str().is_some());
    assert!(first["created"]["size"].as_u64().is_some());
    assert_eq!(first["created"]["has_images"], false);

    // 带 `{}` 正文同样收（可选体的显式形状）。
    let (status, second) = send(&r, "POST", "/api/v1/backups", Some("{}"));
    assert_eq!(status, StatusCode::CREATED, "{second}");
    let name2 = second["created"]["name"].as_str().unwrap().to_owned();
    assert_ne!(name1, name2);

    // 垃圾正文 = 400；带体的非 JSON 类型 = 415（跨站表单正文不静默当无体）。
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        send(&r, "POST", "/api/v1/backups", Some(r#"{"note":1}"#)),
        "未知字段",
    );
    expect_error(
        StatusCode::UNSUPPORTED_MEDIA_TYPE,
        "unsupported_media_type",
        send_ct(
            &r,
            "POST",
            "/api/v1/backups",
            Some("text/plain"),
            r#"{"note":1}"#,
        ),
        "带体非 JSON",
    );

    // 列表新→旧，字段齐全。
    let (status, list) = send(&r, "GET", "/api/v1/backups", None);
    assert_eq!(status, StatusCode::OK, "{list}");
    assert_eq!(list["total"], 2);
    assert_eq!(list["items"][0]["name"], name2);
    assert_eq!(list["items"][1]["name"], name1);

    // 数据信息三行：库大小 / 备份数与最新名 / 回收站条数。
    let (status, info) = send(&r, "GET", "/api/v1/data-info", None);
    assert_eq!(status, StatusCode::OK, "{info}");
    assert!(info["db_size"].as_u64().is_some_and(|s| s > 0), "{info}");
    assert_eq!(info["backup_count"], 2);
    assert_eq!(info["latest_backup"], name2);
    assert_eq!(info["trash_count"], 0);

    // 备份后改数据（建卡组 + 软删另一份 → 回收站 +1），恢复后回到备份时点。
    let (status, deck) = send(
        &r,
        "POST",
        "/api/v1/decks",
        Some(r#"{"main_nation":"苏联","ally_nation":"美国"}"#),
    );
    assert_eq!(status, StatusCode::CREATED, "{deck}");
    let deck_id = deck["id"].as_str().unwrap().to_owned();
    let (status, _) = send(&r, "DELETE", &format!("/api/v1/decks/{deck_id}"), None);
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, info) = send(&r, "GET", "/api/v1/data-info", None);
    assert_eq!(info["trash_count"], 1, "软删后回收站条数");

    // 恢复：连接换库 + 重开（state.rs Option<Store> 换库协议），库照常可用。
    let (status, report) = send(
        &r,
        "POST",
        &format!("/api/v1/backups/{name1}/restore"),
        None,
    );
    assert_eq!(status, StatusCode::OK, "{report}");
    // 恢复前自动安全副本（manual，在列表里）。
    assert!(report["safety"]
        .as_str()
        .is_some_and(|s| s.starts_with("manual-")));
    assert_eq!(report["images_included"], false);
    assert_eq!(report["images_restored"], 0);
    assert!(report["image_error"].is_null());
    // 数据回到备份时点：卡组消失（软删行也被换掉），回收站归零。
    let (status, list) = send(&r, "GET", "/api/v1/decks", None);
    assert_eq!(status, StatusCode::OK, "恢复后库必须照常可用 {list}");
    assert_eq!(list["total"], 0);
    let (_, info) = send(&r, "GET", "/api/v1/data-info", None);
    assert_eq!(info["trash_count"], 0);
    // 安全副本在列表里（manual 类）。
    let (_, list) = send(&r, "GET", "/api/v1/backups", None);
    let names: Vec<&str> = list["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|b| b["name"].as_str())
        .collect();
    assert!(
        names.contains(&report["safety"].as_str().unwrap()),
        "安全副本应入列表：{names:?}"
    );

    // 错误路径：坏名（形态不过，含 safe- 前缀启动安全副本——不归本册管）与
    // 合法形态但不存在，都是 400（换库前的拒绝）。
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        send(
            &r,
            "POST",
            "/api/v1/backups/safe-20261217-000000.db/restore",
            None,
        ),
        "启动安全副本名",
    );
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        send(
            &r,
            "POST",
            "/api/v1/backups/manual-20261217-000000.txt/restore",
            None,
        ),
        "非 .db 后缀名",
    );
    expect_error(
        StatusCode::BAD_REQUEST,
        "bad_request",
        send(
            &r,
            "POST",
            "/api/v1/backups/manual-20990101-000000.db/restore",
            None,
        ),
        "不存在的备份",
    );

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn backups_rotation_keep_seven() {
    let (st, dir) = state_with_store("backups_prune");
    let r = router(st);
    // 连建 8 份（BACKUP_KEEP=7）：第 8 份响应里应带被移除的最旧一份。
    let mut first_name = None;
    for i in 0..8 {
        let body = if i == 3 { Some("{}") } else { None };
        let (status, resp) = send(&r, "POST", "/api/v1/backups", body);
        assert_eq!(status, StatusCode::CREATED, "{resp}");
        if i == 0 {
            first_name = Some(resp["created"]["name"].as_str().unwrap().to_owned());
        }
        if i == 7 {
            let removed = resp["removed"].as_array().expect("removed");
            assert_eq!(removed.len(), 1, "{resp}");
            assert_eq!(removed[0], first_name.as_deref().unwrap(), "移除的最旧一份");
        } else {
            assert_eq!(resp["removed"].as_array().map(Vec::len), Some(0), "{resp}");
        }
    }
    // 列表停在 7 份。
    let (_, list) = send(&r, "GET", "/api/v1/backups", None);
    assert_eq!(list["total"], 7);

    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn eighth_book_needs_user_db() {
    // 只读装配（没接用户库）：第 8 册端点同第二册口径 503，第一册不受影响。
    let r = router(state());
    for (method, uri, body) in [
        ("GET", "/api/v1/backups", None),
        ("POST", "/api/v1/backups", None),
        (
            "POST",
            "/api/v1/backups/manual-20261217-000000.db/restore",
            None,
        ),
        ("GET", "/api/v1/data-info", None),
    ] {
        expect_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "store_unavailable",
            send(&r, method, uri, body),
            &format!("{method} {uri}（无库）"),
        );
    }
    let (status, _) = send(&r, "GET", "/api/v1/health", None);
    assert_eq!(status, StatusCode::OK);
}

#[test]
fn openapi_contains_eighth_book() {
    let r = router(state());
    let (_, doc) = get(&r, "/api/v1/openapi.json");
    for p in [
        "/api/v1/backups",
        "/api/v1/backups/{name}/restore",
        "/api/v1/data-info",
    ] {
        assert!(doc["paths"].get(p).is_some(), "openapi 缺第 8 册路径 {p}");
    }
    for s in [
        "BackupItemDto",
        "BackupListResponse",
        "CreateBackupRequest",
        "CreateBackupResponse",
        "RestoreReportDto",
        "DataInfoResponse",
    ] {
        assert!(
            doc["components"]["schemas"].get(s).is_some(),
            "缺 schema {s}"
        );
    }
}
