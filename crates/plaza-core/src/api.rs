mod models;
#[cfg(test)]
mod tests;
pub use models::*;

use std::{sync::Arc, time::Duration};

use arc_swap::ArcSwapOption;
use reqwest::{
    Client, Method, RequestBuilder, Response, StatusCode,
    header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue, ORIGIN, REFERER, SET_COOKIE},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use thiserror::Error;
use tokio::sync::Mutex;

const BASE: &str = "https://api.plaza.one";

#[derive(Debug, Default, Deserialize)]
pub struct ErrorBody {
    pub key: Option<String>,
    pub error: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Error)]
pub enum ApiError {
    #[error(transparent)]
    Request(#[from] reqwest::Error),
    #[error("Plaza returned HTTP {status}")]
    Http { status: StatusCode, body: ErrorBody },
    #[error("invalid bearer token")]
    InvalidToken,
    #[error("CSRF bootstrap returned no usable XSRF-TOKEN")]
    MissingCsrf,
    #[error("invalid song id")]
    InvalidSongId,
    #[error("ALTCHA verification unavailable")]
    Challenge,
}

type Result<T> = std::result::Result<T, ApiError>;

fn extract_xsrf_token(headers: &HeaderMap) -> Option<HeaderValue> {
    headers
        .get_all(SET_COOKIE)
        .iter()
        .filter_map(|header| {
            let pair = header.to_str().ok()?.split(';').next()?;
            let (name, value) = pair.split_once('=')?;
            if name.trim() != "XSRF-TOKEN" {
                return None;
            }
            let decoded = urlencoding::decode(value.trim().trim_matches('"')).ok()?;
            if decoded.is_empty() || decoded.eq_ignore_ascii_case("deleted") {
                return None;
            }
            let mut token = HeaderValue::from_str(&decoded).ok()?;
            token.set_sensitive(true);
            Some(token)
        })
        .next_back()
}

async fn check_response(response: Response) -> Result<Response> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    let bytes = response.bytes().await?;
    let body = serde_json::from_slice(&bytes).unwrap_or_else(|_| ErrorBody {
        message: Some(String::from_utf8_lossy(&bytes).into_owned()),
        ..ErrorBody::default()
    });
    Err(ApiError::Http { status, body })
}

/// One cookie jar per session. Restore a saved token with `set_bearer_token`
/// before sharing the client. Login and logout update the bearer in memory.
pub struct ApiClient {
    http: Client,
    base: String,
    bearer: Option<HeaderValue>,
    xsrf: ArcSwapOption<HeaderValue>,
    mutations: Mutex<()>,
}

impl ApiClient {
    pub fn new() -> Result<Self> {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
        headers.insert(ORIGIN, HeaderValue::from_static("https://plaza.one"));
        headers.insert(REFERER, HeaderValue::from_static("https://plaza.one/"));
        headers.insert(
            "X-Requested-With",
            HeaderValue::from_static("XMLHttpRequest"),
        );
        let http = Client::builder()
            .cookie_store(true)
            .default_headers(headers)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .user_agent("NightwavePlazaDesktop/1.0")
            .build()?;
        Ok(Self {
            http,
            base: BASE.to_owned(),
            bearer: None,
            xsrf: ArcSwapOption::empty(),
            mutations: Mutex::new(()),
        })
    }

    pub fn set_bearer_token(&mut self, token: Option<&str>) -> Result<()> {
        self.bearer = match token.map(str::trim).filter(|s| !s.is_empty()) {
            Some(raw) => {
                let value = match raw.split_once(' ') {
                    Some((scheme, value)) if scheme.eq_ignore_ascii_case("bearer") => value.trim(),
                    _ => raw,
                };
                let mut header = HeaderValue::from_str(&format!("Bearer {value}"))
                    .map_err(|_| ApiError::InvalidToken)?;
                header.set_sensitive(true);
                Some(header)
            }
            None => None,
        };
        Ok(())
    }

    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let request = self.http.request(method, format!("{}{path}", self.base));
        match &self.bearer {
            Some(token) => request.header(AUTHORIZATION, token),
            None => request,
        }
    }

    async fn send(&self, request: RequestBuilder) -> Result<Response> {
        let response = request.send().await?;
        if let Some(token) = extract_xsrf_token(response.headers()) {
            self.xsrf.store(Some(Arc::new(token)));
        }
        check_response(response).await
    }

    async fn get<T: DeserializeOwned>(&self, path: &str, page: Option<u32>) -> Result<T> {
        let mut request = self.request(Method::GET, path);
        if let Some(page) = page {
            request = request.query(&[("page", page)]);
        }
        Ok(self.send(request).await?.json().await?)
    }

    async fn bootstrap(&self) -> Result<Arc<HeaderValue>> {
        self.xsrf.store(None);
        let response = self
            .http
            .get(format!("{}/auth/csrf-cookie", self.base))
            .send()
            .await?;
        let response = check_response(response).await?;
        let token = Arc::new(extract_xsrf_token(response.headers()).ok_or(ApiError::MissingCsrf)?);
        self.xsrf.store(Some(token.clone()));
        Ok(token)
    }

    pub async fn csrf_cookie(&self) -> Result<()> {
        let _guard = self.mutations.lock().await;
        self.bootstrap().await?;
        Ok(())
    }

    async fn mutate(
        &self,
        method: Method,
        path: &str,
        body: Option<&impl Serialize>,
    ) -> Result<Response> {
        // Keep bootstrap, mutation and the single 419 retry together for this session.
        let _guard = self.mutations.lock().await;
        let token = match self.xsrf.load_full() {
            Some(token) => token,
            None => self.bootstrap().await?,
        };
        let build = |xsrf: &HeaderValue| {
            let request = self
                .request(method.clone(), path)
                .header("X-XSRF-TOKEN", xsrf);
            match body {
                Some(data) => request.json(data),
                None => request,
            }
        };
        match self.send(build(&token)).await {
            Err(ApiError::Http { status, .. }) if status.as_u16() == 419 => {
                tracing::debug!("Refreshing expired Plaza CSRF cookie");
                let fresh = self.bootstrap().await?;
                self.send(build(&fresh)).await
            }
            result => result,
        }
    }

    async fn post<T: DeserializeOwned>(&self, path: &str, body: &impl Serialize) -> Result<T> {
        Ok(self
            .mutate(Method::POST, path, Some(body))
            .await?
            .json()
            .await?)
    }

    pub async fn status(&self) -> Result<Status> {
        self.get("/v2/status", None).await
    }

    pub async fn song(&self, id: &str) -> Result<SongDetails> {
        if matches!(id, "" | "." | "..") {
            return Err(ApiError::InvalidSongId);
        }
        self.get(&format!("/v2/songs/{}", urlencoding::encode(id)), None)
            .await
    }

    pub async fn history(&self, page: u32) -> Result<History> {
        self.get("/v2/history", Some(page)).await
    }

    pub async fn ratings(&self, range: RatingsRange, page: u32) -> Result<Page<Rating>> {
        let range = match range {
            RatingsRange::Overtime => "overtime",
            RatingsRange::Weekly => "weekly",
            RatingsRange::Monthly => "monthly",
        };
        self.get(&format!("/v2/ratings/{range}"), Some(page)).await
    }

    pub async fn react(&self, reaction: Reaction) -> Result<ReactionCount> {
        self.post("/v2/reactions", &json!({ "reaction": reaction }))
            .await
    }

    pub async fn news(&self, page: u32) -> Result<Page<News>> {
        self.get("/v2/news", Some(page)).await
    }

    pub async fn latest_news(&self) -> Result<Resource<News>> {
        self.get("/v2/news/latest", None).await
    }

    pub async fn backgrounds(&self) -> Result<Resource<Vec<BackgroundImage>>> {
        self.get("/v2/backgrounds", None).await
    }

    pub async fn random_background(&self) -> Result<Resource<BackgroundImage>> {
        self.get("/v2/backgrounds/random", None).await
    }

    pub async fn altcha_challenge(&self) -> Result<Challenge> {
        self.get("/altcha-challenge", None).await
    }

    /// Issue a fresh ALTCHA v1 payload for a single user-submitted form.
    pub async fn captcha_response(&self) -> Result<String> {
        use altcha_lib_rs::{Payload, solve_challenge};
        use base64::{Engine, engine::general_purpose::STANDARD};
        let c = self.altcha_challenge().await?;
        if c.max_number > 1_000_000 || c.salt.len() > 1024 {
            return Err(ApiError::Challenge);
        }
        tokio::task::spawn_blocking(move || {
            let algorithm = c.algorithm.parse().map_err(|_| ApiError::Challenge)?;
            let number = solve_challenge(
                &c.challenge,
                &c.salt,
                Some(algorithm),
                Some(c.max_number),
                0,
            )
            .map_err(|_| ApiError::Challenge)?;
            let payload = Payload {
                algorithm,
                challenge: c.challenge,
                number,
                salt: c.salt,
                signature: c.signature,
                took: None,
            };
            Ok(STANDARD.encode(serde_json::to_vec(&payload).map_err(|_| ApiError::Challenge)?))
        })
        .await
        .map_err(|_| ApiError::Challenge)?
    }

    /// The registration form only requires a successful status. Some versions
    /// of the service return an empty body instead of a profile.
    pub async fn submit_registration(&self, form: &Registration<'_>) -> Result<()> {
        self.mutate(Method::POST, "/v2/users", Some(form)).await?;
        Ok(())
    }

    pub async fn register(&self, form: &Registration<'_>) -> Result<User> {
        self.post("/v2/users", form).await
    }

    async fn authenticate(&mut self, path: &str, form: &Login<'_>) -> Result<LoginResponse> {
        let response: LoginResponse = self.post(path, form).await?;
        self.set_bearer_token(response.token.as_deref())?;
        Ok(response)
    }

    pub async fn login(&mut self, form: &Login<'_>) -> Result<LoginResponse> {
        self.authenticate("/v2/auth/login", form).await
    }

    /// Desktop sign-in. Persist the returned token in the OS credential store.
    pub async fn token(&mut self, form: &Login<'_>) -> Result<LoginResponse> {
        self.authenticate("/v2/auth/token", form).await
    }

    pub async fn logout(&mut self) -> Result<ActionResult> {
        let response = self
            .mutate(Method::POST, "/v2/auth/logout", None::<&()>)
            .await?;
        self.bearer = None;
        Ok(response.json().await?)
    }

    pub async fn reset_password(
        &self,
        email: &str,
        captcha_response: &str,
    ) -> Result<ActionResult> {
        self.post(
            "/v2/auth/reset-password",
            &json!({ "email": email, "captcha_response": captcha_response }),
        )
        .await
    }

    pub async fn confirm_password(&self, password: &str, token: &str) -> Result<ActionResult> {
        self.post(
            "/v2/auth/confirm-password",
            &json!({ "password": password, "token": token }),
        )
        .await
    }

    pub async fn profile(&self) -> Result<UserResource> {
        self.get("/v2/users/me", None).await
    }

    pub async fn user_stats(&self) -> Result<UserResource<UserStats>> {
        self.get("/v2/users/me/stats", None).await
    }

    pub async fn update_profile(&self, form: &ProfileUpdate<'_>) -> Result<UserResource> {
        Ok(self
            .mutate(Method::PUT, "/v2/users/me", Some(form))
            .await?
            .json()
            .await?)
    }

    pub async fn update_password(
        &self,
        current_password: &str,
        password: &str,
    ) -> Result<ActionResult> {
        let data = json!({ "current_password": current_password, "password": password });
        Ok(self
            .mutate(Method::PUT, "/v2/users/me/password", Some(&data))
            .await?
            .json()
            .await?)
    }

    pub async fn delete_profile(&mut self, current_password: &str) -> Result<()> {
        let data = json!({ "current_password": current_password });
        self.mutate(Method::DELETE, "/v2/users/me", Some(&data))
            .await?;
        self.bearer = None;
        Ok(())
    }

    pub async fn favorites(&self, page: u32) -> Result<Page<Favorite>> {
        self.get("/v2/users/me/favorites", Some(page)).await
    }

    pub async fn add_favorite(&self, song_id: &str) -> Result<ActionResult> {
        self.post("/v2/users/me/favorites", &json!({ "song_id": song_id }))
            .await
    }

    pub async fn delete_favorite(&self, id: u64) -> Result<ActionResult> {
        let path = format!("/v2/users/me/favorites/{id}");
        Ok(self
            .mutate(Method::DELETE, &path, None::<&()>)
            .await?
            .json()
            .await?)
    }

    pub async fn export_favorites(&self) -> Result<FavoritesExport> {
        Ok(self
            .mutate(Method::POST, "/v2/users/me/favorites/export", None::<&()>)
            .await?
            .json()
            .await?)
    }
}
