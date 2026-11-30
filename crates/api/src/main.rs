//! BharatLaw Phase 1 — stateless axum REST API + MCP server.
//! One read-only SQLite connection is opened per request; only the DB path is
//! held in shared state (rusqlite::Connection is Send but not Sync).

use std::fs;
use std::net::SocketAddr;
use std::path::Path as FsPath;

use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::cors::CorsLayer;

use api::{db, i18n, models};
use models::ActDetail;

#[derive(Debug)]
struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn internal(msg: impl Into<String>) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            message: msg.into(),
        }
    }
    fn not_found(msg: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            message: msg.into(),
        }
    }
    fn bad_request(msg: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            message: msg.into(),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(e: rusqlite::Error) -> Self {
        ApiError::internal(format!("Database query failed: {e}"))
    }
}

#[derive(Clone)]
struct AppState {
    db_path: String,
}

impl AppState {
    fn open(&self) -> Result<Connection, ApiError> {
        Connection::open_with_flags(&self.db_path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| {
            ApiError::internal(format!(
                "Database not available at '{}'. Run the indexer to build it. Details: {}",
                self.db_path, e
            ))
        })
    }
}

// ---------------------------------------------------------------------------
// REST handlers

#[derive(Debug, Deserialize)]
struct SearchQuery {
    q: Option<String>,
    branch: Option<String>,
    jurisdiction: Option<String>,
    lang: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LangQuery {
    lang: Option<String>,
}

fn locale(lang: &Option<String>) -> &str {
    lang.as_deref().unwrap_or("en")
}

#[derive(Debug, Deserialize)]
struct ActsQuery {
    status: Option<String>,
    branch: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
    lang: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DiffQuery {
    from: Option<String>,
    to: Option<String>,
    lang: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BranchQuery {
    branch: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
    lang: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AliasQuery {
    alias: Option<String>,
}

async fn healthz() -> Json<Value> {
    Json(json!({ "ok": true }))
}

async fn search_handler(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Result<Json<models::SearchResponse>, ApiError> {
    let conn = state.open()?;
    let q = query.q.unwrap_or_default();
    let branch = query.branch.as_deref();
    let jurisdiction = query.jurisdiction.as_deref().unwrap_or("all");
    let lang = locale(&query.lang);
    let mut response = db::search_in(&conn, &q, branch, jurisdiction)?;
    response.lang = lang.to_string();
    if i18n::is_hi(lang) {
        response.fallback_to_en = !i18n::localize_search(&conn, &mut response);
    }
    Ok(Json(response))
}

async fn acts_handler(
    State(state): State<AppState>,
    Query(query): Query<ActsQuery>,
) -> Result<Json<models::ActsResponse>, ApiError> {
    let conn = state.open()?;
    let lang = locale(&query.lang);
    let mut response = db::load_acts(
        &conn,
        query.status.as_deref(),
        query.branch.as_deref(),
        query.limit.unwrap_or(200).clamp(1, 500),
        query.offset.unwrap_or(0).max(0),
    )?;
    response.lang = lang.to_string();
    if i18n::is_hi(lang) {
        response.fallback_to_en = !i18n::localize_acts(&conn, &mut response.acts);
    }
    Ok(Json(response))
}

async fn act_handler(
    Path(act_id): Path<String>,
    State(state): State<AppState>,
    Query(query): Query<LangQuery>,
) -> Result<Json<ActDetail>, ApiError> {
    let conn = state.open()?;
    let lang = locale(&query.lang);
    let mut act = db::load_act(&conn, &act_id)?
        .ok_or_else(|| ApiError::not_found(format!("Act '{act_id}' not found")))?;
    let sha = db::latest_commit_sha(&conn, &act_id)?.unwrap_or_else(|| act.latest_commit.clone());
    let mut sections = db::load_sections(&conn, &act_id, &sha)?;
    let mut revisions = db::load_revisions(&conn, &act_id)?;
    let mut fallback = false;
    if i18n::is_hi(lang) {
        fallback = !i18n::localize_act(&conn, &mut act);
        fallback |= !i18n::localize_sections(&conn, &act_id, &mut sections);
        fallback |= !i18n::localize_revisions(&conn, &mut revisions);
    }
    Ok(Json(ActDetail {
        act,
        toc: db::toc(&sections),
        sections,
        revisions,
        lang: lang.to_string(),
        fallback_to_en: fallback,
    }))
}

async fn revision_handler(
    Path((act_id, sha)): Path<(String, String)>,
    State(state): State<AppState>,
    Query(query): Query<LangQuery>,
) -> Result<Json<models::RevisionDetail>, ApiError> {
    let conn = state.open()?;
    let lang = locale(&query.lang);
    let mut act = db::load_act(&conn, &act_id)?
        .ok_or_else(|| ApiError::not_found(format!("Act '{act_id}' not found")))?;
    let mut revision = db::load_revision(&conn, &act_id, &sha)?.ok_or_else(|| {
        ApiError::not_found(format!("Revision '{sha}' not found for act '{act_id}'"))
    })?;
    let mut sections = db::load_sections(&conn, &act_id, &sha)?;
    let mut fallback = false;
    if i18n::is_hi(lang) {
        fallback = !i18n::localize_act(&conn, &mut act);
        fallback |= !i18n::localize_revisions(&conn, std::slice::from_mut(&mut revision));
        fallback |= !i18n::localize_sections(&conn, &act_id, &mut sections);
    }
    Ok(Json(models::RevisionDetail {
        act,
        revision,
        toc: db::toc(&sections),
        sections,
        lang: lang.to_string(),
        fallback_to_en: fallback,
    }))
}

async fn diff_handler(
    Path(act_id): Path<String>,
    State(state): State<AppState>,
    Query(query): Query<DiffQuery>,
) -> Result<Json<models::DiffResponse>, ApiError> {
    let from = query.from.unwrap_or_default();
    let to = query.to.unwrap_or_default();
    if from.is_empty() || to.is_empty() {
        return Err(ApiError::bad_request("Both 'from' and 'to' are required"));
    }
    let conn = state.open()?;
    let lang = locale(&query.lang);
    let mut response = db::diff_act(&conn, &act_id, &from, &to)?;
    response.lang = lang.to_string();
    if i18n::is_hi(lang) {
        response.fallback_to_en = !i18n::localize_diff(&conn, &mut response, &from, &to);
    }
    Ok(Json(response))
}

async fn section_history_handler(
    Path((act_id, section_num)): Path<(String, String)>,
    State(state): State<AppState>,
    Query(query): Query<LangQuery>,
) -> Result<Json<models::SectionHistoryResponse>, ApiError> {
    let conn = state.open()?;
    let lang = locale(&query.lang);
    let mut response = db::section_history(&conn, &act_id, &section_num)?;
    response.lang = lang.to_string();
    if i18n::is_hi(lang) {
        for entry in &mut response.revisions {
            let hi = conn
                .query_row(
                    "SELECT body_md_hi FROM sections WHERE act_id=?1 AND section_num=?2 \
                     AND commit_sha=?3 AND body_md_hi IS NOT NULL AND body_md_hi != '' LIMIT 1",
                    rusqlite::params![act_id, section_num, entry.commit_sha],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .unwrap_or(None);
            if let Some(body) = hi {
                entry.to_body_hi = Some(body.clone());
                entry.to_body = body;
                entry.words = i18n::words(&entry.from_body, &entry.to_body);
            } else {
                response.fallback_to_en = true;
            }
        }
    }
    Ok(Json(response))
}

async fn amendments_handler(
    State(state): State<AppState>,
    Query(query): Query<BranchQuery>,
) -> Result<Json<models::AmendmentsResponse>, ApiError> {
    let branch = query.branch.unwrap_or_else(|| "main".to_string());
    let limit = query.limit.unwrap_or(200).clamp(1, 500);
    let offset = query.offset.unwrap_or(0).max(0);
    let conn = state.open()?;
    let lang = locale(&query.lang);
    let mut response = db::load_amendments(&conn, &branch, limit, offset)?;
    response.lang = lang.to_string();
    if i18n::is_hi(lang) {
        response.fallback_to_en = !i18n::localize_revisions(&conn, &mut response.amendments);
    }
    Ok(Json(response))
}

async fn crosswalk_handler(
    State(state): State<AppState>,
    Query(query): Query<LangQuery>,
) -> Result<Json<models::CrosswalkResponse>, ApiError> {
    let dir = std::env::var("CROSSWALKS_DIR").unwrap_or_else(|_| "data/crosswalks".to_string());
    let path = FsPath::new(&dir).join("ipc-bns.json");
    let text = fs::read_to_string(&path).map_err(|e| {
        ApiError::not_found(format!(
            "Crosswalk not available at {}: {e}",
            path.display()
        ))
    })?;
    let source: Vec<models::CrosswalkSource> = serde_json::from_str(&text)
        .map_err(|e| ApiError::internal(format!("Invalid crosswalk JSON: {e}")))?;
    let conn = state.open()?;
    let lang = locale(&query.lang);
    let mut response = db::load_crosswalk(&conn, &source)?;
    response.lang = lang.to_string();
    if i18n::is_hi(lang) {
        for mapping in &mut response.mappings {
            let pairs = [
                (mapping.ipc_act_id.clone(), mapping.ipc_section.clone()),
                (mapping.bns_act_id.clone(), mapping.bns_section.clone()),
            ];
            for (index, (act_id, section)) in pairs.into_iter().enumerate() {
                let hi = conn
                    .query_row(
                        "SELECT body_md_hi FROM sections WHERE act_id=?1 AND section_num=?2 \
                         AND body_md_hi IS NOT NULL AND body_md_hi != '' ORDER BY rowid DESC LIMIT 1",
                        rusqlite::params![act_id, section],
                        |row| row.get::<_, String>(0),
                    )
                    .optional()
                    .unwrap_or(None);
                if let Some(hi) = hi {
                    if index == 0 {
                        mapping.ipc_text = hi;
                    } else {
                        mapping.bns_text = hi;
                    }
                } else {
                    response.fallback_to_en = true;
                }
            }
        }
    }
    Ok(Json(response))
}

fn resolve_redirect(alias: &str) -> Option<String> {
    let path = std::env::var("ACT_REDIRECTS").unwrap_or_else(|_| "data/act-redirects.json".into());
    let text = fs::read_to_string(path).ok()?;
    let document: Value = serde_json::from_str(&text).ok()?;
    let rows = document.get("redirects")?.as_array()?;
    let mut current = alias.to_string();
    for _ in 0..10 {
        let next = rows.iter().find_map(|row| {
            let from = row.get("from_id").and_then(Value::as_str)?;
            if from.eq_ignore_ascii_case(&current) {
                row.get("to_id").and_then(Value::as_str).map(str::to_string)
            } else {
                None
            }
        });
        match next {
            Some(to) if !to.eq_ignore_ascii_case(&current) => current = to,
            _ => break,
        }
    }
    if current.eq_ignore_ascii_case(alias) {
        None
    } else {
        Some(current)
    }
}

async fn alias_resolve_handler(
    State(state): State<AppState>,
    Query(query): Query<AliasQuery>,
) -> Result<Json<Value>, ApiError> {
    let alias = query.alias.unwrap_or_default();
    if alias.trim().is_empty() {
        return Err(ApiError::bad_request("'alias' is required"));
    }
    let conn = state.open()?;
    let act_id = db::resolve_alias(&conn, &alias)?
        .or_else(|| resolve_redirect(&alias))
        .unwrap_or_default();
    Ok(Json(json!({ "alias": alias, "act_id": act_id })))
}

// ---------------------------------------------------------------------------
// MCP (JSON-RPC 2.0, Streamable HTTP single request/response)

fn rpc_ok(id: Value, result: Value) -> Response {
    (
        StatusCode::OK,
        Json(json!({ "jsonrpc": "2.0", "id": id, "result": result })),
    )
        .into_response()
}

fn rpc_error(id: Value, code: i64, message: &str) -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message }
        })),
    )
        .into_response()
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "search_indian_laws",
            "description": "Instant title/alias/number lookup plus full-text search over Indian law sections.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search text" },
                    "branch": { "type": "string", "enum": ["main", "upcoming"], "description": "Branch filter" },
                    "jurisdiction": { "type": "string", "enum": ["all", "central", "constitution", "br"], "description": "Jurisdiction filter (default all)" },
                    "lang": { "type": "string", "enum": ["en", "hi"], "description": "Response language (default en)" }
                },
                "required": ["query"]
            }
        },
        {
            "name": "get_act_section",
            "description": "Fetch one section of an Act, optionally at a named revision.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "act_id": { "type": "string" },
                    "section_num": { "type": "string" },
                    "revision": { "type": "string", "description": "Commit SHA; defaults to the latest revision" },
                    "lang": { "type": "string", "enum": ["en", "hi"], "description": "Response language (default en)" }
                },
                "required": ["act_id", "section_num"]
            }
        },
        {
            "name": "get_amendment_history",
            "description": "List the amendment revisions recorded for an Act on a branch.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "act_id": { "type": "string" },
                    "branch": { "type": "string", "description": "Defaults to main" }
                },
                "required": ["act_id"]
            }
        },
        {
            "name": "diff_act_revisions",
            "description": "Word-level diff of one Act between two revision SHAs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "act_id": { "type": "string" },
                    "from": { "type": "string", "description": "From commit SHA" },
                    "to": { "type": "string", "description": "To commit SHA" }
                },
                "required": ["act_id", "from", "to"]
            }
        }
    ])
}

fn required_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("'{key}' is required"))
}

fn call_tool(conn: &Connection, name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "search_indian_laws" => {
            let query = required_str(args, "query")?;
            let branch = args.get("branch").and_then(Value::as_str);
            let jurisdiction = args
                .get("jurisdiction")
                .and_then(Value::as_str)
                .unwrap_or("all");
            let lang = args
                .get("lang")
                .and_then(Value::as_str)
                .unwrap_or("en")
                .to_string();
            let mut response =
                db::search_in(conn, query, branch, jurisdiction).map_err(|e| e.to_string())?;
            response.lang = lang.clone();
            if i18n::is_hi(&lang) {
                response.fallback_to_en = !i18n::localize_search(conn, &mut response);
            }
            serde_json::to_value(response).map_err(|e| e.to_string())
        }
        "get_act_section" => {
            let act_id = required_str(args, "act_id")?;
            let section_num = required_str(args, "section_num")?;
            let sha = args
                .get("revision")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| db::latest_commit_sha(conn, act_id).ok().flatten())
                .ok_or_else(|| format!("Act '{act_id}' has no revisions"))?;
            let mut section = db::load_sections(conn, act_id, &sha)
                .map_err(|e| e.to_string())?
                .into_iter()
                .find(|s| s.section_num == section_num);
            let lang = args
                .get("lang")
                .and_then(Value::as_str)
                .unwrap_or("en")
                .to_string();
            let mut fallback_to_en = false;
            if i18n::is_hi(&lang) {
                if let Some(section) = section.as_mut() {
                    fallback_to_en = !i18n::localize_sections(conn, act_id, std::slice::from_mut(section));
                }
            }
            Ok(json!({ "act_id": act_id, "revision": sha, "section": section, "lang": lang, "fallback_to_en": fallback_to_en }))
        }
        "get_amendment_history" => {
            let act_id = required_str(args, "act_id")?;
            let branch = args.get("branch").and_then(Value::as_str).unwrap_or("main");
            let amendments: Vec<_> = db::load_revisions(conn, act_id)
                .map_err(|e| e.to_string())?
                .into_iter()
                .filter(|r| r.branch == branch)
                .collect();
            Ok(json!({ "act_id": act_id, "branch": branch, "amendments": amendments }))
        }
        "diff_act_revisions" => {
            let act_id = required_str(args, "act_id")?;
            let from = required_str(args, "from")?;
            let to = required_str(args, "to")?;
            serde_json::to_value(db::diff_act(conn, act_id, from, to).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())
        }
        other => Err(format!("Unknown tool: {other}")),
    }
}

async fn mcp_post(State(state): State<AppState>, body: Bytes) -> Response {
    let request: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => return rpc_error(Value::Null, -32700, &format!("Parse error: {e}")),
    };
    let id = request.get("id").cloned().unwrap_or(Value::Null);
    let method = request
        .get("method")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));

    match method.as_str() {
        "notifications/initialized" => StatusCode::ACCEPTED.into_response(),
        "initialize" => {
            let protocol_version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18");
            rpc_ok(
                id,
                json!({
                    "protocolVersion": protocol_version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "bharatlaw", "version": "0.1.0" }
                }),
            )
        }
        "tools/list" => rpc_ok(id, json!({ "tools": tool_definitions() })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let conn = match state.open() {
                Ok(c) => c,
                Err(e) => return rpc_error(id, -32603, &e.message),
            };
            match call_tool(&conn, name, &args) {
                Ok(value) => {
                    let text =
                        serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
                    rpc_ok(id, json!({ "content": [{ "type": "text", "text": text }] }))
                }
                Err(msg) => rpc_ok(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": msg }],
                        "isError": true
                    }),
                ),
            }
        }
        "" => rpc_error(id, -32600, "Invalid Request: missing method"),
        other => rpc_error(id, -32601, &format!("Method not found: {other}")),
    }
}

async fn mcp_get() -> Response {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        Json(json!({
            "error": "Method Not Allowed",
            "message": "The MCP endpoint accepts JSON-RPC 2.0 POST requests only.",
            "hint": "POST /mcp with {\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}"
        })),
    )
        .into_response()
}

#[tokio::main]
async fn main() {
    let db_path = std::env::var("LAWS_DB").unwrap_or_else(|_| "data/laws.db".to_string());
    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8181);

    let state = AppState { db_path };
    let app = Router::new()
        .route("/healthz", get(healthz))
        .route("/api/search", get(search_handler))
        .route("/api/acts", get(acts_handler))
        .route("/api/acts/{actId}", get(act_handler))
        .route("/api/acts/{actId}/revisions/{sha}", get(revision_handler))
        .route("/api/acts/{actId}/diff", get(diff_handler))
        .route(
            "/api/acts/{actId}/sections/{sectionNum}/history",
            get(section_history_handler),
        )
        .route("/api/amendments", get(amendments_handler))
        .route("/api/crosswalks/ipc-bns", get(crosswalk_handler))
        .route("/api/aliases/resolve", get(alias_resolve_handler))
        .route("/mcp", get(mcp_get).post(mcp_post))
        .layer(CorsLayer::permissive())
        .with_state(state.clone());

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    println!(
        "BharatLaw API listening on http://0.0.0.0:{} (DB: {})",
        port, state.db_path
    );
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");
    axum::serve(listener, app).await.expect("server failed");
}
