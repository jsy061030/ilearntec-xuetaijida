//! 本地媒体代理。
//!
//! 浏览器直接访问 jwcmedia 的签名 URL 时，可能缺少 Cookie/Referer 或被跨域策略拦截。
//! 这里通过本地服务转发请求：
//! - 复用登录后的 Cookie Jar
//! - 固定 Referer / Origin
//! - 原样转发 Range，支持 206 分段播放
//! - 把 application/octet-stream 修正为 video/mp4

use std::collections::HashMap;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use url::Url;

use crate::server::AppState;

fn allowed(url: &Url) -> bool {
    if url.scheme() != "https" && url.scheme() != "http" {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    host.ends_with("jlu.edu.cn") || host.ends_with("fifedu.com")
}

pub(crate) async fn media(
    State(state): State<Arc<AppState>>,
    Query(params): Query<HashMap<String, String>>,
    headers: HeaderMap,
) -> Response {
    let Some(raw) = params.get("url") else {
        return (StatusCode::BAD_REQUEST, "missing url").into_response();
    };
    let Ok(target) = Url::parse(raw) else {
        return (StatusCode::BAD_REQUEST, "invalid url").into_response();
    };
    if !allowed(&target) {
        return (StatusCode::FORBIDDEN, "host not allowed").into_response();
    }

    let mut req = state
        .proxy_client
        .get(target.clone())
        .header(header::REFERER, "https://ilearntec.jlu.edu.cn/")
        .header(header::ORIGIN, "https://ilearntec.jlu.edu.cn")
        .header(
            header::USER_AGENT,
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .header(header::ACCEPT, "*/*");

    if let Some(range) = headers.get(header::RANGE) {
        req = req.header(header::RANGE, range);
    }
    if let Some(if_range) = headers.get(header::IF_RANGE) {
        req = req.header(header::IF_RANGE, if_range);
    }

    let upstream = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            log::warn!("媒体代理上游请求失败: {e:#}");
            return (StatusCode::BAD_GATEWAY, "upstream error").into_response();
        }
    };

    let status = upstream.status();
    let upstream_headers = upstream.headers().clone();

    let mut builder = Response::builder().status(status);
    for name in [
        header::CONTENT_LENGTH,
        header::CONTENT_RANGE,
        header::ACCEPT_RANGES,
        header::ETAG,
        header::LAST_MODIFIED,
        header::CACHE_CONTROL,
    ] {
        if let Some(value) = upstream_headers.get(&name) {
            builder = builder.header(name, value);
        }
    }

    // 只设置一次 Content-Type：部分 jwcmedia 响应是 octet-stream，
    // 浏览器用它判断媒体类型时不够积极，这里修正为 video/mp4。
    let content_type = upstream_headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.starts_with("application/octet-stream"))
        .unwrap_or("video/mp4");
    builder = builder.header(header::CONTENT_TYPE, content_type);

    builder = builder
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            "Content-Range, Accept-Ranges, Content-Length, Content-Type",
        )
        .header(header::ACCESS_CONTROL_ALLOW_HEADERS, "Range")
        .header(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS");

    let body = Body::from_stream(upstream.bytes_stream());
    builder.body(body).unwrap_or_else(|_| {
        (StatusCode::INTERNAL_SERVER_ERROR, "build response failed").into_response()
    })
}
