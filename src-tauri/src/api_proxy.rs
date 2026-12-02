use reqwest::Method;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::state::AppState;

const API_BASE_URL: &str = "https://api.plaza.one";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiProxyRequest {
    pub method: String,
    pub path: String,
    pub query: Option<Vec<(String, String)>>,
    pub body: Option<serde_json::Value>,
    pub bearer_token: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiProxyResponse {
    pub status: u16,
    pub data: serde_json::Value,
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

#[tauri::command]
pub async fn api_request(
    state: State<'_, AppState>,
    request: ApiProxyRequest,
) -> Result<ApiProxyResponse, String> {
    let url = build_api_url(&request.path)?;
    let method = Method::from_bytes(request.method.trim().to_ascii_uppercase().as_bytes())
        .map_err(|e| format!("Unsupported HTTP method: {e}"))?;

    let mut builder = state
        .http_client
        .request(method, &url)
        .header("Accept", "application/json")
        .header("Origin", "https://plaza.one")
        .header("Referer", "https://plaza.one/");

    if let Some(query) = request.query.filter(|q| !q.is_empty()) {
        builder = builder.query(&query);
    }

    if let Some(token) = request
        .bearer_token
        .as_deref()
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        builder = builder.bearer_auth(token);
    }

    if let Some(body) = request.body.filter(|b| !b.is_null()) {
        builder = builder.json(&body);
    }

    let response = builder
        .send()
        .await
        .map_err(|e| format!("Network request failed: {e}"))?;

    let status = response.status().as_u16();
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

    Ok(ApiProxyResponse { status, data })
}
