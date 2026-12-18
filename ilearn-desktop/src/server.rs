use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use rust_embed::RustEmbed;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use ilearn_core::api::ApiClient;
use ilearn_core::auth::{AuthClient, PasswordOutcome, QrPoll, Session, WxCodeStatus};
use ilearn_core::models::{Lesson, Record, Term, User, VideoResource};

use crate::proxy;

const PORT_START: u16 = 17890;
const PORT_END: u16 = 17920;
const APP_MARKER: &str = "ilearn-desktop";

#[derive(RustEmbed)]
#[folder = "../ilearn-gui/build/"]
struct Assets;

pub struct ServerHandle {
    pub url: String,
}

pub(crate) struct AppState {
    pub(crate) auth: Mutex<AuthClient>,
    pub(crate) inner: Mutex<Inner>,
    pub(crate) session_path: PathBuf,
    pub(crate) proxy_client: reqwest::Client,
}

pub(crate) struct Inner {
    pub(crate) session: Option<Session>,
    pub(crate) qr_uuid: Option<String>,
    pub(crate) pending_lt: Option<String>,
    pub(crate) pending_execution: Option<String>,
}

#[derive(Serialize)]
struct QrStart {
    image: String,
}

#[derive(Serialize)]
struct QrStatus {
    status: String,
    user: Option<User>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PasswordStart {
    need_second_factor: bool,
    user: Option<User>,
    captcha: Option<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current_version: String,
    pub latest_version: String,
    pub has_update: bool,
    pub url: String,
    pub name: Option<String>,
    pub published_at: Option<String>,
}

#[derive(Deserialize)]
struct PasswordRequest {
    username: String,
    password: String,
}

#[derive(Deserialize)]
struct CaptchaRequest {
    captcha: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubmitWxRequest {
    captcha: String,
    wx_code: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LessonsQuery {
    term_year: String,
    term: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecordsQuery {
    term_id: String,
    lesson_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VideoQuery {
    resource_id: String,
}

#[derive(Deserialize)]
struct SubtitleQuery {
    url: String,
}

struct ApiError(String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": self.0 })),
        )
            .into_response()
    }
}

impl From<String> for ApiError {
    fn from(value: String) -> Self {
        Self(value)
    }
}

fn err(e: impl std::fmt::Display) -> ApiError {
    ApiError(format!("{e:#}"))
}

fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

fn version_is_newer(latest: &str, current: &str) -> bool {
    let latest = latest.trim_start_matches('v');
    let current = current.trim_start_matches('v');
    match (
        semver::Version::parse(latest),
        semver::Version::parse(current),
    ) {
        (Ok(latest), Ok(current)) => latest > current,
        _ => latest != current,
    }
}

async fn save_session(auth: &AuthClient, path: &PathBuf) {
    if let Err(e) = auth.save_session(path) {
        log::warn!("保存会话失败: {e:#}");
    }
}

pub async fn start(cache_dir: PathBuf) -> anyhow::Result<ServerHandle> {
    std::fs::create_dir_all(&cache_dir)?;
    let auth = AuthClient::new(&cache_dir)?;
    let proxy_client = reqwest::Client::builder()
        .cookie_provider(auth.jar())
        .redirect(reqwest::redirect::Policy::limited(10))
        .build()?;
    let session_path = cache_dir.join("session.json");

    let state = Arc::new(AppState {
        auth: Mutex::new(auth),
        inner: Mutex::new(Inner {
            session: None,
            qr_uuid: None,
            pending_lt: None,
            pending_execution: None,
        }),
        session_path,
        proxy_client,
    });

    let app = Router::new()
        .route("/api/health", get(health))
        .route("/api/version", get(app_version))
        .route("/api/check_update", get(check_update))
        .route("/api/load_session", get(load_session))
        .route("/api/start_qr", post(start_qr))
        .route("/api/poll_qr", get(poll_qr))
        .route("/api/start_password", post(start_password))
        .route("/api/refresh_captcha", post(refresh_captcha))
        .route("/api/request_wx", post(request_wx))
        .route("/api/submit_wx", post(submit_wx))
        .route("/api/logout", post(logout))
        .route("/api/terms", get(get_terms))
        .route("/api/lessons", get(get_lessons))
        .route("/api/records", get(get_records))
        .route("/api/video", get(get_video))
        .route("/api/subtitle", get(get_subtitle))
        .route("/media", get(proxy::media))
        .fallback(static_handler)
        .with_state(state);

    let mut last_error = None;
    for port in PORT_START..=PORT_END {
        match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
            Ok(listener) => {
                let url = format!("http://127.0.0.1:{port}");
                // 记录实际端口，下一次启动只需探测这一个端口即可复用已有实例。
                let _ = std::fs::write(port_file_path(), port.to_string());
                log::info!("本地服务已启动: {url}");
                tokio::spawn(async move {
                    if let Err(e) = axum::serve(listener, app).await {
                        log::error!("本地服务退出: {e:#}");
                    }
                });
                return Ok(ServerHandle { url });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
                last_error = Some(e);
                continue;
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(anyhow::anyhow!(
        "无法绑定 {PORT_START}-{PORT_END} 端口: {}",
        last_error
            .map(|e| e.to_string())
            .unwrap_or_else(|| "端口被占用".to_string())
    ))
}

fn port_file_path() -> PathBuf {
    cache_dir().join("port.txt")
}

/// 退出时清理端口记录；即使崩溃残留，下次探测失败后也会被覆盖。
pub fn clear_port_file() {
    let _ = std::fs::remove_file(port_file_path());
}

fn probe_health(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(80)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(200)));
    if stream
        .write_all(b"GET /api/health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
        .is_err()
    {
        return false;
    }
    let mut response = Vec::new();
    let mut chunk = [0u8; 1024];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                response.extend_from_slice(&chunk[..n]);
                if response.len() >= 4096 {
                    break;
                }
            }
        }
    }
    let text = String::from_utf8_lossy(&response);
    text.contains(&format!("\"app\":\"{APP_MARKER}\""))
}

/// 探测是否已有本程序实例在运行。
///
/// 优先读取上次记录的端口；没有记录时只探测默认端口。仅通过本地 `/api/health`
/// 的 app 标记识别，避免把其他占用 17890 的程序误认为本程序。
pub fn find_existing() -> Option<String> {
    let mut candidates = Vec::new();
    if let Ok(text) = std::fs::read_to_string(port_file_path()) {
        if let Ok(port) = text.trim().parse::<u16>() {
            if (PORT_START..=PORT_END).contains(&port) {
                candidates.push(port);
            }
        }
    }
    if !candidates.contains(&PORT_START) {
        candidates.push(PORT_START);
    }
    for port in candidates {
        if probe_health(port) {
            return Some(format!("http://127.0.0.1:{port}"));
        }
    }
    None
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "app": APP_MARKER,
        "version": env!("CARGO_PKG_VERSION"),
    }))
}

async fn app_version() -> Json<String> {
    Json(env!("CARGO_PKG_VERSION").to_string())
}

pub async fn fetch_update() -> anyhow::Result<UpdateInfo> {
    let client = reqwest::Client::builder()
        .user_agent("ilearn-desktop-updater")
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()?;
    let resp = client
        .get("https://api.github.com/repos/jsy061030/ilearntec-xuetaijida/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await?;
    let status = resp.status();
    let text = resp.text().await?;
    if !status.is_success() {
        anyhow::bail!(
            "GitHub API HTTP {status}: {}",
            ilearn_core::util::safe_truncate(&text, 200)
        );
    }
    let json: serde_json::Value = serde_json::from_str(&text)?;
    let tag = json
        .get("tag_name")
        .and_then(|v| v.as_str())
        .ok_or_else(|| anyhow::anyhow!("GitHub Release 缺少 tag_name"))?;
    let latest_version = tag.trim_start_matches('v').to_string();
    let current_version = env!("CARGO_PKG_VERSION").to_string();
    Ok(UpdateInfo {
        has_update: version_is_newer(&latest_version, &current_version),
        current_version,
        latest_version,
        url: json
            .get("html_url")
            .and_then(|v| v.as_str())
            .unwrap_or("https://github.com/jsy061030/ilearntec-xuetaijida/releases")
            .to_string(),
        name: json
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::to_string),
        published_at: json
            .get("published_at")
            .and_then(|v| v.as_str())
            .map(str::to_string),
    })
}

async fn check_update() -> Result<Json<UpdateInfo>, ApiError> {
    fetch_update().await.map(Json).map_err(err)
}

async fn load_session(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Option<User>>, ApiError> {
    let auth = state.auth.lock().await;
    let mut inner = state.inner.lock().await;

    match auth.load_session(&state.session_path) {
        Ok(true) => match auth.cached_session().await {
            Some(session) => {
                let user = session.user.clone();
                inner.session = Some(session);
                Ok(Json(Some(user)))
            }
            None => {
                drop(inner);
                drop(auth);
                let mut auth = state.auth.lock().await;
                let _ = auth.reset();
                Ok(Json(None))
            }
        },
        _ => Ok(Json(None)),
    }
}

async fn start_qr(State(state): State<Arc<AppState>>) -> Result<Json<QrStart>, ApiError> {
    let mut auth = state.auth.lock().await;
    auth.reset().map_err(err)?;
    let _ = std::fs::remove_file(&state.session_path);
    let (uuid, path) = auth.generate_qr().await.map_err(err)?;
    let mut inner = state.inner.lock().await;
    inner.session = None;
    inner.qr_uuid = Some(uuid);
    inner.pending_lt = None;
    inner.pending_execution = None;

    let bytes = std::fs::read(&path).map_err(err)?;
    Ok(Json(QrStart {
        image: data_url("image/png", &bytes),
    }))
}

async fn poll_qr(State(state): State<Arc<AppState>>) -> Result<Json<QrStatus>, ApiError> {
    let auth = state.auth.lock().await;
    let uuid = {
        let inner = state.inner.lock().await;
        inner
            .qr_uuid
            .clone()
            .ok_or_else(|| ApiError("请先生成二维码".into()))?
    };

    match auth.poll_qr(&uuid).await.map_err(err)? {
        QrPoll::Pending => Ok(Json(QrStatus {
            status: "pending".into(),
            user: None,
        })),
        QrPoll::Expired => Ok(Json(QrStatus {
            status: "expired".into(),
            user: None,
        })),
        QrPoll::Scanned(session) => {
            let user = session.user.clone();
            let mut inner = state.inner.lock().await;
            inner.session = Some(session);
            inner.qr_uuid = None;
            save_session(&auth, &state.session_path).await;
            Ok(Json(QrStatus {
                status: "scanned".into(),
                user: Some(user),
            }))
        }
    }
}

async fn start_password(
    State(state): State<Arc<AppState>>,
    Json(req): Json<PasswordRequest>,
) -> Result<Json<PasswordStart>, ApiError> {
    let mut auth = state.auth.lock().await;
    auth.reset().map_err(err)?;
    let _ = std::fs::remove_file(&state.session_path);

    let form = auth.fetch_login_form().await.map_err(err)?;
    match auth
        .submit_password(&form, &req.username, &req.password)
        .await
        .map_err(err)?
    {
        PasswordOutcome::Complete(session) => {
            let user = session.user.clone();
            {
                let mut inner = state.inner.lock().await;
                inner.session = Some(session);
                inner.pending_lt = None;
                inner.pending_execution = None;
            }
            save_session(&auth, &state.session_path).await;
            Ok(Json(PasswordStart {
                need_second_factor: false,
                user: Some(user),
                captcha: None,
            }))
        }
        PasswordOutcome::NeedSecondFactor { lt, execution } => {
            let captcha_path = auth.fetch_captcha().await.map_err(err)?;
            let bytes = std::fs::read(&captcha_path).map_err(err)?;
            let mime = if captcha_path.extension().and_then(|s| s.to_str()) == Some("png") {
                "image/png"
            } else {
                "image/jpeg"
            };
            {
                let mut inner = state.inner.lock().await;
                inner.pending_lt = Some(lt);
                inner.pending_execution = Some(execution);
            }
            Ok(Json(PasswordStart {
                need_second_factor: true,
                user: None,
                captcha: Some(data_url(mime, &bytes)),
            }))
        }
    }
}

async fn refresh_captcha(State(state): State<Arc<AppState>>) -> Result<Json<String>, ApiError> {
    let auth = state.auth.lock().await;
    let path = auth.fetch_captcha().await.map_err(err)?;
    let bytes = std::fs::read(&path).map_err(err)?;
    let mime = if path.extension().and_then(|s| s.to_str()) == Some("png") {
        "image/png"
    } else {
        "image/jpeg"
    };
    Ok(Json(data_url(mime, &bytes)))
}

async fn request_wx(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CaptchaRequest>,
) -> Result<Json<String>, ApiError> {
    let auth = state.auth.lock().await;
    match auth.request_wx_code(&req.captcha).await.map_err(err)? {
        WxCodeStatus::Sent => Ok(Json("sent".into())),
        WxCodeStatus::Unknown => Ok(Json("unknown".into())),
    }
}

async fn submit_wx(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SubmitWxRequest>,
) -> Result<Json<User>, ApiError> {
    let auth = state.auth.lock().await;
    let (lt, execution) = {
        let inner = state.inner.lock().await;
        (
            inner
                .pending_lt
                .clone()
                .ok_or_else(|| ApiError("缺少登录状态，请重新提交密码".into()))?,
            inner
                .pending_execution
                .clone()
                .ok_or_else(|| ApiError("缺少登录状态，请重新提交密码".into()))?,
        )
    };

    let session = auth
        .submit_verification(&lt, &execution, &req.captcha, &req.wx_code)
        .await
        .map_err(err)?;
    let user = session.user.clone();
    {
        let mut inner = state.inner.lock().await;
        inner.session = Some(session);
        inner.pending_lt = None;
        inner.pending_execution = None;
    }
    save_session(&auth, &state.session_path).await;
    Ok(Json(user))
}

async fn logout(State(state): State<Arc<AppState>>) -> Result<Json<()>, ApiError> {
    let mut auth = state.auth.lock().await;
    auth.reset().map_err(err)?;
    let mut inner = state.inner.lock().await;
    inner.session = None;
    inner.qr_uuid = None;
    inner.pending_lt = None;
    inner.pending_execution = None;
    let _ = std::fs::remove_file(&state.session_path);
    Ok(Json(()))
}

async fn session_client(state: &Arc<AppState>) -> Result<reqwest::Client, ApiError> {
    let inner = state.inner.lock().await;
    inner
        .session
        .as_ref()
        .map(|s| s.client.clone())
        .ok_or_else(|| ApiError("未登录".into()))
}

async fn get_terms(State(state): State<Arc<AppState>>) -> Result<Json<Vec<Term>>, ApiError> {
    let client = session_client(&state).await?;
    let terms = ApiClient::new(client).terms().await.map_err(err)?;
    Ok(Json(terms))
}

async fn get_lessons(
    State(state): State<Arc<AppState>>,
    Query(q): Query<LessonsQuery>,
) -> Result<Json<Vec<Lesson>>, ApiError> {
    let client = session_client(&state).await?;
    let lessons = ApiClient::new(client)
        .lessons(&q.term_year, &q.term)
        .await
        .map_err(err)?;
    Ok(Json(lessons))
}

async fn get_records(
    State(state): State<Arc<AppState>>,
    Query(q): Query<RecordsQuery>,
) -> Result<Json<Vec<Record>>, ApiError> {
    let client = session_client(&state).await?;
    let records = ApiClient::new(client)
        .records(&q.term_id, &q.lesson_id)
        .await
        .map_err(err)?;
    Ok(Json(records))
}

async fn get_video(
    State(state): State<Arc<AppState>>,
    Query(q): Query<VideoQuery>,
) -> Result<Json<VideoResource>, ApiError> {
    let client = session_client(&state).await?;
    let api = ApiClient::new(client);
    api.ensure_res_session().await.map_err(err)?;
    let resource = api.video_resource(&q.resource_id).await.map_err(err)?;
    Ok(Json(resource))
}

async fn get_subtitle(
    State(state): State<Arc<AppState>>,
    Query(q): Query<SubtitleQuery>,
) -> Result<Response, ApiError> {
    let client = session_client(&state).await?;
    let bytes = ApiClient::new(client)
        .download_bytes(&q.url)
        .await
        .map_err(err)?;
    let text = String::from_utf8_lossy(&bytes).to_string();
    Ok(Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "text/vtt; charset=utf-8")
        .body(Body::from(text))
        .map_err(err)?)
}

async fn static_handler(uri: Uri) -> Response {
    let requested = uri.path().trim_start_matches('/');
    let requested = if requested.is_empty() {
        "index.html"
    } else {
        requested
    };

    let (asset, served_path, fallback_index) = match Assets::get(requested) {
        Some(file) => (Some(file), requested, false),
        None if !requested.contains('.') => match Assets::get("index.html") {
            Some(file) => (Some(file), "index.html", true),
            None => (None, "", false),
        },
        None => (None, "", false),
    };

    match asset {
        Some(file) => {
            let mime = mime_guess::from_path(served_path).first_or_octet_stream();
            let mut builder = Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime.as_ref());
            if served_path == "index.html" || fallback_index {
                // 入口页不缓存，保证版本更新后浏览器能立即拿到新的哈希资源引用。
                builder = builder.header(header::CACHE_CONTROL, "no-cache");
            }
            builder
                .body(Body::from(file.data.into_owned()))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
        }
        None => (StatusCode::NOT_FOUND, "not found").into_response(),
    }
}

pub fn cache_dir() -> PathBuf {
    if let Some(dirs) = directories::ProjectDirs::from("com", "jlu", "ilearn") {
        dirs.cache_dir().join("desktop")
    } else {
        PathBuf::from("./ilearn-cache")
    }
}

#[allow(dead_code)]
fn _keep_headers(_headers: HeaderMap) {}
