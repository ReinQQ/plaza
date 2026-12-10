use std::collections::HashMap;
use std::sync::RwLock;
use std::time::Duration;

use reqwest::Method;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderName, HeaderValue, SET_COOKIE};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::state::AppState;

const API_BASE_URL: &str = "https://api.plaza.one";
const ORIGIN_HEADER: &str = "https://plaza.one";
const REFERER_HEADER: &str = "https://plaza.one/";
const CSRF_COOKIE_PATH: &str = "auth/csrf-cookie";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiProxyRequest {
    pub method: String,
    pub path: String,
    pub query: Option<Vec<(String, String)>>,
    pub body: Option<serde_json::Value>,
    pub bearer_token: Option<String>,
    #[serde(default)]
    pub headers: Option<HashMap<String, String>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiProxyResponse {
    pub status: u16,
    pub data: serde_json::Value,
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub headers: HashMap<String, String>,
}

struct ParsedRequestHeaders {
    accept: Option<String>,
    authorization: Option<String>,
    xsrf_token: Option<String>,
    extra: Vec<(HeaderName, HeaderValue)>,
}

pub fn build_http_client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .cookie_store(true)
        .timeout(Duration::from_secs(15))
        .user_agent("NightwavePlazaDesktop/1.0")
        .build()
}

pub fn build_api_url(path: &str) -> Result<String, String> {
    let trimmed = path.trim().trim_start_matches('/');
    if trimmed.is_empty()
        || trimmed.contains("://")
        || trimmed.contains("..")
        || trimmed.contains('\\')
        || trimmed.starts_with('/')
    {
        return Err("Invalid API path".to_string());
    }

    Ok(format!("{API_BASE_URL}/{trimmed}"))
}

fn is_mutating_method(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

fn extract_xsrf_token(headers: &HeaderMap) -> Option<String> {
    let mut latest = None;

    for header in headers.get_all(SET_COOKIE) {
        let Ok(raw) = header.to_str() else {
            continue;
        };
        let Some(cookie_pair) = raw.split(';').next() else {
            continue;
        };
        let Some((name, value)) = cookie_pair.split_once('=') else {
            continue;
        };
        if name.trim() != "XSRF-TOKEN" {
            continue;
        }

        let trimmed = value.trim().trim_matches('"');
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("deleted") {
            continue;
        }

        if let Ok(decoded) = urlencoding::decode(trimmed) {
            let token = decoded.into_owned();
            if !token.is_empty() {
                latest = Some(token);
            }
        }
    }

    latest
}

fn read_xsrf_token(lock: &RwLock<Option<String>>) -> Option<String> {
    lock.read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
}

fn store_xsrf_token(lock: &RwLock<Option<String>>, headers: &HeaderMap) {
    if let Some(token) = extract_xsrf_token(headers) {
        let mut guard = lock
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *guard = Some(token);
    }
}

fn parse_request_headers(
    headers: Option<&HashMap<String, String>>,
) -> Result<ParsedRequestHeaders, String> {
    let mut parsed = ParsedRequestHeaders {
        accept: None,
        authorization: None,
        xsrf_token: None,
        extra: Vec::new(),
    };

    let Some(map) = headers else {
        return Ok(parsed);
    };

    for (key, value) in map {
        let trimmed_key = key.trim();
        let trimmed_val = value.trim();
        if trimmed_key.is_empty() || trimmed_val.is_empty() {
            continue;
        }

        if trimmed_key.eq_ignore_ascii_case("accept") {
            parsed.accept = Some(trimmed_val.to_string());
        } else if trimmed_key.eq_ignore_ascii_case("authorization") {
            parsed.authorization = Some(trimmed_val.to_string());
        } else if trimmed_key.eq_ignore_ascii_case("x-xsrf-token") {
            parsed.xsrf_token = Some(trimmed_val.to_string());
        } else if trimmed_key.eq_ignore_ascii_case("origin")
            || trimmed_key.eq_ignore_ascii_case("referer")
            || trimmed_key.eq_ignore_ascii_case("x-requested-with")
            || trimmed_key.eq_ignore_ascii_case("host")
            || trimmed_key.eq_ignore_ascii_case("content-length")
            || trimmed_key.eq_ignore_ascii_case("cookie")
        {
            continue;
        } else {
            let header_name = HeaderName::from_bytes(trimmed_key.as_bytes())
                .map_err(|e| format!("Invalid header name '{trimmed_key}': {e}"))?;
            let header_value = HeaderValue::from_str(trimmed_val)
                .map_err(|e| format!("Invalid header value for '{trimmed_key}': {e}"))?;
            parsed.extra.push((header_name, header_value));
        }
    }

    Ok(parsed)
}

async fn fetch_csrf_cookie(state: &AppState) -> Result<Option<String>, String> {
    let url = format!("{API_BASE_URL}/{CSRF_COOKIE_PATH}");
    let response = state
        .http_client
        .get(&url)
        .header(ACCEPT, "application/json")
        .header("Origin", ORIGIN_HEADER)
        .header("Referer", REFERER_HEADER)
        .header("X-Requested-With", "XMLHttpRequest")
        .send()
        .await
        .map_err(|e| format!("CSRF cookie request failed: {e}"))?;

    store_xsrf_token(&state.xsrf_token, response.headers());
    Ok(read_xsrf_token(&state.xsrf_token))
}

async fn send_once(
    state: &AppState,
    method: &Method,
    url: &str,
    request: &ApiProxyRequest,
    parsed_headers: &ParsedRequestHeaders,
    stored_xsrf: Option<&str>,
) -> Result<reqwest::Response, String> {
    let accept_value = parsed_headers
        .accept
        .as_deref()
        .unwrap_or("application/json");

    let mut builder = state
        .http_client
        .request(method.clone(), url)
        .header(ACCEPT, accept_value)
        .header("Origin", ORIGIN_HEADER)
        .header("Referer", REFERER_HEADER)
        .header("X-Requested-With", "XMLHttpRequest");

    for (name, value) in &parsed_headers.extra {
        builder = builder.header(name, value);
    }

    if let Some(token) = request
        .bearer_token
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        if token.len() >= 7 && token[..7].eq_ignore_ascii_case("bearer ") {
            builder = builder.header(AUTHORIZATION, token);
        } else {
            builder = builder.bearer_auth(token);
        }
    } else if let Some(auth) = parsed_headers.authorization.as_deref() {
        builder = builder.header(AUTHORIZATION, auth);
    }

    if is_mutating_method(method)
        && let Some(xsrf) = parsed_headers.xsrf_token.as_deref().or(stored_xsrf)
    {
        builder = builder.header("X-XSRF-TOKEN", xsrf);
    }

    if let Some(query) = request.query.as_deref().filter(|q| !q.is_empty()) {
        builder = builder.query(query);
    }

    if let Some(body) = request.body.as_ref().filter(|b| !b.is_null()) {
        builder = builder.json(body);
    }

    let response = builder
        .send()
        .await
        .map_err(|e| format!("Network request failed: {e}"))?;

    store_xsrf_token(&state.xsrf_token, response.headers());
    Ok(response)
}

fn collect_response_headers(headers: &HeaderMap) -> HashMap<String, String> {
    let mut result = HashMap::new();
    for (name, value) in headers {
        if *name == SET_COOKIE {
            continue;
        }
        if let Ok(val) = value.to_str() {
            result.insert(name.as_str().to_string(), val.to_string());
        }
    }
    result
}

#[tauri::command]
pub async fn api_request(
    state: State<'_, AppState>,
    request: ApiProxyRequest,
) -> Result<ApiProxyResponse, String> {
    let url = build_api_url(&request.path)?;
    let method = Method::from_bytes(request.method.trim().to_ascii_uppercase().as_bytes())
        .map_err(|e| format!("Unsupported HTTP method: {e}"))?;
    let parsed_headers = parse_request_headers(request.headers.as_ref())?;

    let mutating = is_mutating_method(&method);
    let is_csrf_endpoint = request.path.trim().trim_start_matches('/') == CSRF_COOKIE_PATH;

    let mut stored_xsrf = if mutating && parsed_headers.xsrf_token.is_none() {
        match read_xsrf_token(&state.xsrf_token) {
            Some(token) => Some(token),
            None if !is_csrf_endpoint => fetch_csrf_cookie(&state).await?,
            None => None,
        }
    } else {
        None
    };

    let mut response = send_once(
        &state,
        &method,
        &url,
        &request,
        &parsed_headers,
        stored_xsrf.as_deref(),
    )
    .await?;

    if response.status().as_u16() == 419
        && mutating
        && parsed_headers.xsrf_token.is_none()
        && !is_csrf_endpoint
    {
        stored_xsrf = fetch_csrf_cookie(&state).await?;
        response = send_once(
            &state,
            &method,
            &url,
            &request,
            &parsed_headers,
            stored_xsrf.as_deref(),
        )
        .await?;
    }

    let status = response.status().as_u16();
    let headers = collect_response_headers(response.headers());
    let raw_bytes = response
        .bytes()
        .await
        .map_err(|e| format!("Failed to read response body: {e}"))?;

    let data = if raw_bytes.is_empty() {
        serde_json::Value::Null
    } else {
        match serde_json::from_slice::<serde_json::Value>(&raw_bytes) {
            Ok(json) => json,
            Err(_) => serde_json::json!({
                "message": String::from_utf8_lossy(&raw_bytes).to_string()
            }),
        }
    };

    Ok(ApiProxyResponse {
        status,
        data,
        headers,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_xsrf_token_decodes_percent_encoding() {
        let mut headers = HeaderMap::new();
        headers.append(
            SET_COOKIE,
            HeaderValue::from_static("laravel_session=abc123%3D; path=/; HttpOnly"),
        );
        headers.append(
            SET_COOKIE,
            HeaderValue::from_static(
                "XSRF-TOKEN=eyJpdiI6InRlc3Q%2B%2F123%3D%3D; expires=Thu, 10-Dec-2026 06:05:00 GMT; path=/",
            ),
        );

        let token = extract_xsrf_token(&headers);
        assert_eq!(token.as_deref(), Some("eyJpdiI6InRlc3Q+/123=="));
    }

    #[test]
    fn test_extract_xsrf_token_ignores_deleted_or_empty() {
        let mut headers = HeaderMap::new();
        headers.append(
            SET_COOKIE,
            HeaderValue::from_static("XSRF-TOKEN=deleted; path=/"),
        );
        assert_eq!(extract_xsrf_token(&headers), None);

        let mut empty_headers = HeaderMap::new();
        empty_headers.append(SET_COOKIE, HeaderValue::from_static("XSRF-TOKEN=; path=/"));
        assert_eq!(extract_xsrf_token(&empty_headers), None);
    }

    #[test]
    fn test_is_mutating_method() {
        assert!(is_mutating_method(&Method::POST));
        assert!(is_mutating_method(&Method::PUT));
        assert!(is_mutating_method(&Method::PATCH));
        assert!(is_mutating_method(&Method::DELETE));
        assert!(!is_mutating_method(&Method::GET));
        assert!(!is_mutating_method(&Method::HEAD));
    }

    #[test]
    fn test_parse_request_headers_extracts_auth_accept_and_xsrf() {
        let mut raw = HashMap::new();
        raw.insert("Accept".to_string(), "application/vnd.api+json".to_string());
        raw.insert("authorization".to_string(), "Bearer abc".to_string());
        raw.insert("x-xsrf-token".to_string(), "custom-csrf".to_string());
        raw.insert("X-Custom".to_string(), "value".to_string());
        raw.insert("Cookie".to_string(), "should=skip".to_string());

        let parsed = parse_request_headers(Some(&raw)).expect("valid headers should parse");
        assert_eq!(parsed.accept.as_deref(), Some("application/vnd.api+json"));
        assert_eq!(parsed.authorization.as_deref(), Some("Bearer abc"));
        assert_eq!(parsed.xsrf_token.as_deref(), Some("custom-csrf"));
        assert_eq!(parsed.extra.len(), 1);
    }
}
