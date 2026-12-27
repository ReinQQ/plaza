use super::*;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};

#[test]
fn csrf_uses_last_valid_cookie_and_decodes_it_once() {
    let mut headers = HeaderMap::new();
    for raw in [
        "plaza_session=abc",
        "XSRF-TOKEN=deleted",
        "XSRF-TOKEN=;",
        "XSRF-TOKEN=%FF",
        "XSRF-TOKEN=%0A",
    ] {
        headers.append(SET_COOKIE, HeaderValue::from_static(raw));
    }
    assert!(extract_xsrf_token(&headers).is_none());
    headers.append(SET_COOKIE, HeaderValue::from_static("XSRF-TOKEN=old"));
    headers.append(
        SET_COOKIE,
        HeaderValue::from_static("XSRF-TOKEN=\"a%2B%2F%3D%2520\"; path=/"),
    );
    assert_eq!(extract_xsrf_token(&headers).unwrap(), "a+/=%20");
}

#[test]
fn status_song_and_history_allow_nullable_fields() {
    let song = json!({"id":"abc","title":"Title","artist":"Artist","album":null,
        "length":180,"artwork_src":"cover","preview_src":null});
    let status: Status = serde_json::from_value(json!({"song":song,"position":1,
        "listeners":25,"reactions":2,"updated_at":123}))
    .unwrap();
    assert_eq!(status.song.album, None);
    for likes in [json!("42"), json!(42)] {
        let details: SongDetails = serde_json::from_value(json!({"data":song,
            "stats":{"likes":likes,"first_played_at":null},"current_user":{"favorite_id":7}}))
        .unwrap();
        assert_eq!(details.stats.likes, 42);
        assert_eq!(details.current_user.unwrap().favorite_id, Some(7));
    }
    let history: History = serde_json::from_value(json!({
        "data":[{"played_at":100,"song":song}],"date_range":{"from_date":90,"to_date":100},
        "meta":{"current_page":1,"last_page":1,"from":1,"to":1,"per_page":50,"path":"/","total":1}
    }))
    .unwrap();
    assert_eq!(history.data[0].song, status.song);
}

#[test]
fn profile_and_login_have_distinct_envelopes() {
    let user = json!({"id":1,"username":"u","email":"u@example.org","created_at":100});
    let profile: UserResource =
        serde_json::from_value(json!({"data":user,"current_reaction":2})).unwrap();
    let login: LoginResponse = serde_json::from_value(json!({"data":user,"token":null})).unwrap();
    assert_eq!(profile.current_reaction, Some(Reaction::Star));
    assert_eq!(profile.data, login.data);
    assert!(login.token.is_none());
}

#[tokio::test]
async fn bootstrap_and_one_retry_with_updated_cookie_and_same_body() {
    for success in [true, false] {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut api = ApiClient::new().unwrap();
        api.base = format!("http://{}", listener.local_addr().unwrap());
        api.set_bearer_token(Some("Bearer test")).unwrap();
        let serve = async {
            for i in 0..4 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut buf = [0; 8192];
                let mut n = 0;
                let request = loop {
                    let read = socket.read(&mut buf[n..]).await.unwrap();
                    assert_ne!(read, 0);
                    n += read;
                    let raw = std::str::from_utf8(&buf[..n]).unwrap();
                    if raw.contains("\r\n\r\n")
                        && (i % 2 == 0 || raw.ends_with(r#"{"reaction":2}"#))
                    {
                        break raw.to_ascii_lowercase();
                    }
                };
                assert!(request.contains("origin: https://plaza.one\r\n"));
                assert!(request.contains("referer: https://plaza.one/\r\n"));
                assert!(request.contains("x-requested-with: xmlhttprequest"));
                let token = if i < 2 { "old" } else { "fresh" };
                let response = if i % 2 == 0 {
                    assert!(request.starts_with("get /auth/csrf-cookie "));
                    format!(
                        "204 OK\r\nSet-Cookie: XSRF-TOKEN={token}%3D; Path=/\r\nSet-Cookie: plaza_session=id; Path=/\r\n\r\n"
                    )
                } else {
                    assert!(request.starts_with("post /v2/reactions "));
                    assert!(request.contains(&format!("x-xsrf-token: {token}=")));
                    assert!(request.contains("plaza_session=id"));
                    assert!(request.contains("authorization: bearer test\r\n"));
                    if success && i == 3 {
                        "200 OK\r\n\r\n{\"reactions\":3}"
                    } else {
                        "419 Expired\r\n\r\n{\"key\":\"expired\"}"
                    }
                    .to_owned()
                };
                socket
                    .write_all(format!("HTTP/1.1 {response}").as_bytes())
                    .await
                    .unwrap();
            }
            drop(listener);
        };
        let (_, result) = tokio::time::timeout(Duration::from_secs(5), async {
            tokio::join!(serve, api.react(Reaction::Star))
        })
        .await
        .unwrap();
        if success {
            assert_eq!(result.unwrap().reactions, 3);
        } else {
            assert!(
                matches!(result,Err(ApiError::Http{status,body}) if status.as_u16()==419 && body.key.as_deref()==Some("expired"))
            );
        }
    }
}
