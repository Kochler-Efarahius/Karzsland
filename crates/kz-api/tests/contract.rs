//! T06 契约测试（axum 测试客户端 = tower oneshot）：真实 1745 卡语料直打 Router，
//! 断言响应形状 + 计数基线 + 筛选/排序/分页语义。错误体口径见模块 doc。

use axum::{body::Body, http::Request, http::StatusCode};
use kz_api::{load_data, router, ApiState};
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
