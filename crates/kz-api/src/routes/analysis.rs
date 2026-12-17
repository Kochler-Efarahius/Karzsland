//! 第 6 册（T71）：数据分析端点——compute / cancel / state（任务 id + 取消语义）。
//!
//! - `POST /analysis/compute`：受理即回 `202 {task_id, status:"running"}`，计算在
//!   `spawn_blocking` 阻塞池跑（第三册卡组图先例——不占接口工作线程）；锁内只做
//!   查表装配（卡组 → DeckSpec），不持锁算。
//! - `GET /analysis/tasks/{task_id}`：轮询状态 / 取结果（running / done+result /
//!   failed+error / cancelled）。
//! - `POST /analysis/cancel`：**取消 = 标记取消、结果永不采纳**（T70「任务 id 失配
//!   丢弃」同语义——kz-core compute 是纯 CPU 纯函数，OS 线程无法安全硬杀；在途
//!   任务跑完自然消亡，回包因状态已取消被 [`crate::state::AnalysisJobs::finish`]
//!   丢弃）。已终结的任务取消回其当前实况（done / failed），不是 409。
//! - `GET|PUT|DELETE /analysis/state/{deck_id}`：`analysis_states` 行读写
//!   （kz-store 同一出口，界面存档同一张表）；存档 JSON = 界面 GUI 同形
//!   （`{version, params, targets, routes_n}`），PUT 校验形状（未知字段 /
//!   卡组外目标码 = 400）。

use std::time::Instant;

use axum::{
    extract::{rejection::JsonRejection, Path as AxPath, State},
    http::StatusCode,
    Json,
};
use serde_json::{json, Value};

use kz_core::analysis::{
    compute::{
        ComputeOutput, ComputeParams, DeckSpec, HandRow, HandSide, RetrievalOut, RoutesOut,
        SeriesOut, Strategies, StrategyPoint, TargetSpec, UnionHand,
    },
    Margins, Metrics,
};
use kz_core::index::OfficialData;
use kz_core::{Deck, Strategy};

use crate::dto::{
    AnalysisParamsDto, AnalysisStateDto, AnalysisTargetDto, CancelRequest, ComputeRequest,
    PutStateRequest, TaskDto, TaskStatusDto,
};
use crate::error::{ApiError, ApiResult, ApiStatusResult, ErrorBody};
use crate::state::{json_body, with_store, AnalysisJobs, ApiState, JobStatus};

/// 存档形状版本（界面 `persist::STATE_VERSION` 同值——同一份 JSON 的两侧）。
const STATE_VERSION: u32 = 1;

/// `strategy` / `primary` 键名 → kz-core 枚举（未知值 = 400，不静默）。
fn parse_strategy(s: &str) -> Result<Strategy, ApiError> {
    match s {
        "none" => Ok(Strategy::None),
        "old" => Ok(Strategy::Old),
        "new" => Ok(Strategy::New),
        other => Err(ApiError::BadRequest(format!(
            "strategy 未知值「{other}」（只收 none / old / new）"
        ))),
    }
}

fn parse_primary(s: &str) -> Result<HandSide, ApiError> {
    match s {
        "first" => Ok(HandSide::First),
        "second" => Ok(HandSide::Second),
        other => Err(ApiError::BadRequest(format!(
            "primary 未知值「{other}」（只收 first / second）"
        ))),
    }
}

/// 参数 DTO → 引擎参数包（省略 = None，引擎按缺省钳制）。
fn build_params(dto: &AnalysisParamsDto) -> Result<ComputeParams, ApiError> {
    Ok(ComputeParams {
        m: dto.m,
        x_s: dto.x_s,
        h_s: dto.h_s,
        k: dto.k,
        b: dto.b,
        q: dto.q,
        tstar: dto.tstar,
        cursor: dto.cursor,
        t1: dto.t1,
        t2: dto.t2,
        strategy: dto.strategy.as_deref().map(parse_strategy).transpose()?,
        primary: dto.primary.as_deref().map(parse_primary).transpose()?,
        retrieval_enabled: dto.retrieval_enabled.unwrap_or(false),
        ts: dto.ts,
        j: dto.j,
        routes_enabled: dto.routes_enabled.unwrap_or(false),
        routes: dto.routes.clone().unwrap_or_default(),
    })
}

/// 卡组 + 请求目标 → 牌组解析包：y 缺省 = 卡组内张数、c 缺省 1（与界面播种同
/// 口径）；label = 官方卡名（码解析不到 = 原样码）。目标码不在卡表 = 400。
fn build_deck_spec<'a>(
    deck: &Deck,
    targets: impl Iterator<Item = &'a AnalysisTargetDto>,
    data: &OfficialData,
) -> Result<DeckSpec, ApiError> {
    let mut specs = Vec::new();
    for t in targets {
        let count = deck.card_count(&t.card_id);
        if count == 0 {
            return Err(ApiError::BadRequest(format!(
                "目标 {} 不在卡组 {} 的卡表里",
                t.card_id, deck.id
            )));
        }
        let label = data
            .card(&t.card_id)
            .or_else(|| {
                data.by_import_code
                    .get(&t.card_id)
                    .and_then(|id| data.card(id))
            })
            .map(|c| c.name.clone())
            .unwrap_or_else(|| t.card_id.clone());
        specs.push(TargetSpec {
            label,
            y: t.y.unwrap_or(u32::from(count)),
            raw_c: t.c.unwrap_or(1),
        });
    }
    Ok(DeckSpec {
        m_default: u32::from(deck.total_count()) + 1,
        targets: specs,
    })
}

/// compute 包一层 `catch_unwind`（A4 挂账拍板 A）：计算在 `spawn_blocking` 里，
/// kz-core 若 panic 会中止闭包、[`AnalysisJobs::finish`] 永不执行，任务永远停在
/// running。这里接住 panic 折成 `Err("内部错误…")`（落 [`JobStatus::Failed`]），
/// 引擎正常拒算（`AnalysisError`）原样穿透不受影响。
fn compute_guarded(
    f: impl FnOnce() -> Result<ComputeOutput, kz_core::analysis::AnalysisError>,
) -> Result<ComputeOutput, String> {
    // 闭包只借用调用方拥有的 spec/params， unwind 安全由 AssertUnwindSafe 背书
    //（panic 后数据即弃，不跨 unwind 使用）。
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(out) => out.map_err(|e| e.to_string()),
        Err(payload) => {
            let why = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "未知 panic".into());
            Err(format!("内部错误（计算线程 panic：{why}）"))
        }
    }
}

#[utoipa::path(
    post, path = "/api/v1/analysis/compute", tag = "analysis",
    request_body = ComputeRequest,
    responses(
        (status = 202, description = "已受理（任务在阻塞池跑），回 task_id", body = TaskDto),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn analysis_compute(
    State(st): State<ApiState>,
    body: Result<Json<ComputeRequest>, JsonRejection>,
) -> ApiStatusResult<TaskDto> {
    let req = json_body(body)?;
    // 锁内只装配（查卡组 / 查官方名），计算不持锁（spawn_blocking 阻塞池）。
    let (spec, params) = with_store(&st, |store| {
        let deck = store
            .deck_get(&req.deck_id)?
            .ok_or_else(|| ApiError::NotFound(format!("卡组 {}", req.deck_id)))?;
        let spec = build_deck_spec(&deck, req.targets.iter(), &st.data)?;
        let params = build_params(req.params.as_ref().unwrap_or(&AnalysisParamsDto::default()))?;
        Ok((spec, params))
    })?;
    let id = st.jobs.next_id();
    st.jobs.insert_running(id);
    let jobs: AnalysisJobs = st.jobs.clone();
    tokio::task::spawn_blocking(move || {
        let t0 = Instant::now();
        let out = compute_guarded(|| kz_core::analysis::compute(&spec, &params));
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        // 状态仍是 Running 才落结果；已取消 = 丢弃（T70 id 失配同语义）。
        jobs.finish(id, || match out {
            Ok(o) => Some(JobStatus::Done(result_json(&o, ms), ms)),
            Err(e) => Some(JobStatus::Failed(e)),
        });
    });
    Ok((
        StatusCode::ACCEPTED,
        Json(TaskDto {
            task_id: id,
            status: "running".into(),
        }),
    ))
}

#[utoipa::path(
    get, path = "/api/v1/analysis/tasks/{task_id}", tag = "analysis",
    params(("task_id" = u64, Path, description = "任务 id")),
    responses(
        (status = 200, body = TaskStatusDto),
        (status = 404, body = ErrorBody),
    )
)]
pub(crate) async fn analysis_task_status(
    State(st): State<ApiState>,
    AxPath(task_id): AxPath<u64>,
) -> ApiResult<TaskStatusDto> {
    let dto = match st.jobs.status(task_id) {
        None => return Err(ApiError::NotFound(format!("分析任务 {task_id}"))),
        Some(JobStatus::Running) => TaskStatusDto {
            task_id,
            status: "running".into(),
            elapsed_ms: None,
            result: None,
            error: None,
        },
        Some(JobStatus::Done(result, ms)) => TaskStatusDto {
            task_id,
            status: "done".into(),
            elapsed_ms: Some(ms),
            result: Some(result),
            error: None,
        },
        Some(JobStatus::Failed(e)) => TaskStatusDto {
            task_id,
            status: "failed".into(),
            elapsed_ms: None,
            result: None,
            error: Some(e),
        },
        Some(JobStatus::Cancelled) => TaskStatusDto {
            task_id,
            status: "cancelled".into(),
            elapsed_ms: None,
            result: None,
            error: None,
        },
    };
    Ok(Json(dto))
}

#[utoipa::path(
    post, path = "/api/v1/analysis/cancel", tag = "analysis",
    request_body = CancelRequest,
    responses(
        (status = 200, description = "取消受理（回取消后的实况状态）", body = TaskDto),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
    )
)]
pub(crate) async fn analysis_cancel(
    State(st): State<ApiState>,
    body: Result<Json<CancelRequest>, JsonRejection>,
) -> ApiResult<TaskDto> {
    let req = json_body(body)?;
    let status = st
        .jobs
        .cancel(req.task_id)
        .ok_or_else(|| ApiError::NotFound(format!("分析任务 {}", req.task_id)))?;
    Ok(Json(TaskDto {
        task_id: req.task_id,
        status: status.into(),
    }))
}

#[utoipa::path(
    get, path = "/api/v1/analysis/state/{deck_id}", tag = "analysis",
    params(("deck_id" = String, Path, description = "卡组 id")),
    responses(
        (status = 200, body = AnalysisStateDto),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn analysis_state_get(
    State(st): State<ApiState>,
    AxPath(deck_id): AxPath<String>,
) -> ApiResult<AnalysisStateDto> {
    let (json, updated_at) = with_store(&st, |store| {
        store
            .deck_get(&deck_id)?
            .ok_or_else(|| ApiError::NotFound(format!("卡组 {deck_id}")))?;
        store
            .analysis_state_get_row(&deck_id)?
            .ok_or_else(|| ApiError::NotFound(format!("卡组 {deck_id} 的分析状态")))
    })?;
    let state: Value = serde_json::from_str(&json)
        .map_err(|e| ApiError::Data(format!("存档 JSON 解析失败：{e}")))?;
    Ok(Json(AnalysisStateDto {
        deck_id,
        state,
        updated_at,
    }))
}

#[utoipa::path(
    put, path = "/api/v1/analysis/state/{deck_id}", tag = "analysis",
    params(("deck_id" = String, Path, description = "卡组 id")),
    request_body = PutStateRequest,
    responses(
        (status = 200, body = AnalysisStateDto),
        (status = 400, body = ErrorBody),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn analysis_state_put(
    State(st): State<ApiState>,
    AxPath(deck_id): AxPath<String>,
    body: Result<Json<PutStateRequest>, JsonRejection>,
) -> ApiResult<AnalysisStateDto> {
    let req = json_body(body)?;
    if let Some(v) = req.version {
        if v != STATE_VERSION {
            return Err(ApiError::BadRequest(format!(
                "version 只支持 {STATE_VERSION}（收到 {v}）"
            )));
        }
    }
    let routes_n = req.routes_n.unwrap_or(1);
    if !(1..=6).contains(&routes_n) {
        return Err(ApiError::BadRequest("routes_n 超出 1–6".into()));
    }
    // 锁内校验（卡组在、目标码在卡表）+ 目标 y/c 补缺省（存档里落具体值，
    // 界面读侧 serde 缺省补齐口径一致）+ 整行覆盖写。
    let (json, updated_at) = with_store(&st, |store| {
        let deck = store
            .deck_get(&deck_id)?
            .ok_or_else(|| ApiError::NotFound(format!("卡组 {deck_id}")))?;
        let targets: Vec<Value> = req
            .targets
            .iter()
            .map(|t| {
                let count = deck.card_count(&t.card_id);
                if count == 0 {
                    return Err(ApiError::BadRequest(format!(
                        "目标 {} 不在卡组 {deck_id} 的卡表里",
                        t.card_id
                    )));
                }
                Ok(json!({
                    "card_id": t.card_id,
                    "y": t.y.unwrap_or(u32::from(count)),
                    "c": t.c.unwrap_or(1),
                }))
            })
            .collect::<Result<_, _>>()?;
        let state = json!({
            "version": STATE_VERSION,
            "params": req.params,
            "targets": targets,
            "routes_n": routes_n,
        });
        let json = serde_json::to_string(&state)
            .map_err(|e| ApiError::Data(format!("存档序列化失败：{e}")))?;
        let now = kz_store::now_iso();
        store.analysis_state_put(&deck_id, &json, &now)?;
        Ok((json, now))
    })?;
    let state: Value = serde_json::from_str(&json).unwrap_or(Value::Null);
    Ok(Json(AnalysisStateDto {
        deck_id,
        state,
        updated_at,
    }))
}

#[utoipa::path(
    delete, path = "/api/v1/analysis/state/{deck_id}", tag = "analysis",
    params(("deck_id" = String, Path, description = "卡组 id")),
    responses(
        (status = 204, description = "已删（「清空导入」同语义；幂等）"),
        (status = 404, body = ErrorBody),
        (status = 503, body = ErrorBody),
    )
)]
pub(crate) async fn analysis_state_delete(
    State(st): State<ApiState>,
    AxPath(deck_id): AxPath<String>,
) -> Result<StatusCode, ApiError> {
    with_store(&st, |store| {
        store
            .deck_get(&deck_id)?
            .ok_or_else(|| ApiError::NotFound(format!("卡组 {deck_id}")))?;
        store.analysis_state_delete(&deck_id)?;
        Ok(())
    })?;
    Ok(StatusCode::NO_CONTENT)
}

// ── compute 输出 → 契约 JSON（键名 = 旧库 Python 返回 dict 的 snake_case 口径）──

fn hand_key(h: HandSide) -> &'static str {
    h.key()
}

fn strategy_key(s: Strategy) -> &'static str {
    match s {
        Strategy::None => "none",
        Strategy::Old => "old",
        Strategy::New => "new",
    }
}

fn kpi_json(k: &kz_core::analysis::Kpi) -> Value {
    json!({
        "t_c": k.t_c, "z_d": k.z_d, "e_d": k.e_d, "e_d_completion": k.e_d_completion,
        "sigma": k.sigma, "cv": k.cv, "e_zs": k.e_zs, "e_zphys": k.e_zphys,
        "eta_d": k.eta_d, "eta_z": k.eta_z, "eta_z_star": k.eta_z_star,
        "cb": k.cb, "cb_phys": k.cb_phys, "t_q": k.t_q, "cte": k.cte,
        "s_tstar": k.s_tstar, "r_tstar": k.r_tstar, "window_prob": k.window_prob,
        "miss": k.miss, "s_nat": k.s_nat, "s_cursor": k.s_cursor, "r_cursor": k.r_cursor,
    })
}

fn series_json(s: &SeriesOut) -> Value {
    json!({"t": s.t, "s": s.s, "f": s.f, "h": s.h, "r": s.r, "l": s.l})
}

fn point_json(p: &StrategyPoint) -> Value {
    json!({"e_d": p.e_d, "s_tstar": p.s_tstar})
}

fn strategies_json(s: &Strategies) -> Value {
    json!({"none": point_json(&s.none), "old": point_json(&s.old), "new": point_json(&s.new)})
}

fn metrics_json(m: &Metrics) -> Value {
    json!({
        "z_d": m.z_d, "t_c": m.t_c, "e_d_completion": m.e_d_completion, "e2": m.e2,
        "variance": m.variance, "sigma": m.sigma, "cv": m.cv, "e_zs": m.e_zs,
        "eta_d": m.eta_d, "eta_z": m.eta_z, "eta_z_star": m.eta_z_star,
        "cb": m.cb, "t_q": m.t_q, "cte": m.cte,
    })
}

fn union_json(u: &UnionHand) -> Value {
    json!({"met": metrics_json(&u.met), "s": u.s, "f": u.f})
}

fn hands_json(rows: &[HandRow]) -> Value {
    Value::Array(rows.iter().map(|h| json!({"k": h.k, "p": h.p})).collect())
}

fn margins_json(m: &Margins) -> Value {
    json!({
        "swaps": m.swaps.iter().map(|s| json!({"i": s.i, "delta": s.delta, "s_delta": s.s_delta})).collect::<Vec<_>>(),
        "thin": m.thin.map(|t| json!({"delta": t.delta, "s_delta": t.s_delta})),
        "bottlenecks": m.bottlenecks.iter().map(|b| json!({"i": b.i, "b": b.b, "beta": b.beta})).collect::<Vec<_>>(),
    })
}

fn retrieval_json(r: &RetrievalOut) -> Value {
    json!({
        "enabled": r.enabled,
        "ts": r.ts,
        "j": r.j,
        "series": r.series.as_ref().map(|per| json!({
            "first": {"baseline": per.first.baseline, "search": per.first.search},
            "second": {"baseline": per.second.baseline, "search": per.second.search},
        })),
    })
}

fn routes_json(r: &RoutesOut) -> Value {
    json!({
        "routes": r.routes,
        "c_ref": r.c_ref,
        "union": {"first": union_json(&r.union.first), "second": union_json(&r.union.second)},
        "series": {"first": r.series.first, "second": r.series.second},
    })
}

/// compute 全量输出 → 契约 JSON（`ms` = 工作线程耗时，任务表回体里另有
/// `elapsed_ms` 顶层字段；此处并入 result 便于单独转存）。
fn result_json(out: &ComputeOutput, ms: f64) -> Value {
    let p = &out.params;
    json!({
        "m": out.m,
        "y": out.y,
        "targets": out.targets.iter().map(|t| json!({"label": t.label, "y": t.y, "c": t.c})).collect::<Vec<_>>(),
        "params": {
            "primary": hand_key(p.primary),
            "x_s": p.x_s, "h_s": p.h_s, "k": p.k, "b": p.b, "q": p.q,
            "tstar": p.tstar, "cursor": p.cursor, "t1": p.t1, "t2": p.t2,
            "strategy": strategy_key(p.strategy),
            "retrieval_enabled": p.retrieval_enabled, "ts": p.ts, "j": p.j,
            "routes_enabled": p.routes_enabled, "routes": p.routes,
        },
        "kpi": {
            "first": kpi_json(&out.kpi.first),
            "second": kpi_json(&out.kpi.second),
        },
        "series": {
            "first": series_json(out.series.get(HandSide::First)),
            "second": series_json(out.series.get(HandSide::Second)),
        },
        "strategies": {
            "first": strategies_json(&out.strategies.first),
            "second": strategies_json(&out.strategies.second),
        },
        "hands": {
            "first": hands_json(out.hands.get(HandSide::First)),
            "second": hands_json(out.hands.get(HandSide::Second)),
        },
        "delta": {"e_d": out.delta.e_d, "s_tstar": out.delta.s_tstar},
        "margins": {
            "first": margins_json(&out.margins.first),
            "second": margins_json(&out.margins.second),
        },
        "retrieval": retrieval_json(&out.retrieval),
        "routes": out.routes.as_ref().map(routes_json),
        "warnings": out.warnings,
        "elapsed_ms": ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// fix-B6b-2 任务 2（A4 挂账拍板 A）：compute panic 被接住折成 Err「内部错误」，
    /// 引擎正常拒算（AnalysisError）原样穿透、不误伤。
    ///
    /// 只能测到 guard 这一半：kz-core 生产 compute 无 unwrap/expect/panic（grep
    /// 核过，panic! 只在测试模块），不改 kz-core（白名单外）就没有能从 HTTP 注入
    /// panic 的输入——全链路（202 → failed「内部错误」）需要 kz-core 加测试钩子。
    #[test]
    fn compute_guarded_turns_panic_into_internal_error() {
        // panic 路径：guard 接住 → Err，任务收尾落 Failed（内部错误）而非永 running。
        let panicked = compute_guarded(|| panic!("boom"));
        let why = panicked.expect_err("panic 应折成 Err");
        assert!(why.contains("内部错误"), "失败原因含「内部错误」：{why}");
        assert!(why.contains("boom"), "panic 载荷进原因便于排障：{why}");

        // 引擎拒算路径：空目标 = NoTargets，走 Ok(Err(..)) 分支原样穿透。
        let spec = DeckSpec {
            m_default: 1,
            targets: Vec::new(),
        };
        let rejected =
            compute_guarded(|| kz_core::analysis::compute(&spec, &ComputeParams::default()));
        match rejected {
            Err(why) => {
                assert!(!why.contains("内部错误"), "引擎原因不走 panic 分支：{why}");
            }
            Ok(_) => panic!("空目标应被引擎拒算"),
        }
    }
}
