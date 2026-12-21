use super::*;
use axum::body::{Body as RequestBody, to_bytes};
use axum::http::{HeaderMap, Request};
use krillion_domain::{Answer, Prompt, Puzzle, Tier};
use tower::ServiceExt;

async fn call(
    router: &Router,
    token: &str,
    path: &str,
    body: Option<Value>,
    expected: u16,
) -> Value {
    let mut req = Request::builder().uri(path);
    if !token.is_empty() {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    let request = if let Some(body) = body {
        req.method("POST")
            .header("content-type", "application/json")
            .body(RequestBody::from(body.to_string()))
            .unwrap()
    } else {
        req.body(RequestBody::empty()).unwrap()
    };
    let response = router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status().as_u16(), expected, "{path}");
    assert_eq!(response.headers()["cache-control"], "no-store");
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let value: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(!value.to_string().contains("secret"));
    if expected >= 400 {
        assert!(value["error"]["code"].is_string());
    }
    value
}

async fn sign_in(router: &Router, name: &str) -> String {
    let auth = call(router, "", "/api/auth/dev", Some(json!({"name":name})), 200).await;
    assert_eq!(auth["user"]["name"], name);
    assert!(auth["accessToken"].is_null());
    auth["sessionToken"].as_str().unwrap().to_owned()
}

#[test]
fn reset_tracks_new_york_in_winter_and_summer() {
    for (utc, day) in [
        ("2026-01-02T04:59:59Z", "2026-01-01"),
        ("2026-01-02T05:00:00Z", "2026-01-02"),
        ("2026-07-02T03:59:59Z", "2026-07-01"),
        ("2026-07-02T04:00:00Z", "2026-07-02"),
    ] {
        assert_eq!(date(utc.parse().unwrap()), day);
    }
}

#[tokio::test]
async fn authenticated_attempt_and_private_answers() {
    let db = Storage::connect("sqlite::memory:").await.unwrap();
    let app = App {
        storage: db.clone(),
        auth: Arc::new(Auth::Dev),
        discord_public_key: String::new(),
        activity_url: String::new(),
        discord_guild_id: String::new(),
        discord_bot_token: String::new(),
    };
    let router = router(app);
    call(&router, "", "/api/nothing", None, 404).await;
    call(&router, "", "/api/daily", None, 401).await;
    call(&router, "invalid", "/api/daily", None, 401).await;
    let token = sign_in(&router, "Diver").await;
    let other = sign_in(&router, "Other").await;
    let empty = call(&router, &token, "/api/daily", None, 503).await;
    assert_eq!(empty["error"]["code"], "DAILY_UNAVAILABLE");
    db.import_puzzle(&Puzzle {
        id: "test".into(),
        schema_version: 1,
        date: date(Utc::now()),
        prompts: (0..ROUND_COUNT)
            .map(|n| Prompt {
                id: n.to_string(),
                text: format!("Clue {n}"),
                answers: vec![Answer {
                    canonical: "sea".into(),
                    aliases: vec!["ocean".into(), "secret".into()],
                    tier: Tier::Rare,
                }],
            })
            .collect(),
    })
    .await
    .unwrap();
    let daily = call(&router, &token, "/api/daily", None, 200).await;
    assert_eq!(daily["roundCount"], 7);
    assert!(daily["attempt"].is_null());
    let attempt = call(&router, &token, "/api/attempts", Some(json!({})), 200).await;
    assert_eq!(attempt["status"], "ready");
    assert!(attempt["round"].is_null());
    let path = format!("/api/attempts/{}", attempt["id"].as_str().unwrap());
    call(&router, &other, &path, None, 404).await;
    let next = format!("{path}/rounds/next");
    call(&router, &token, &next, Some(json!({"index":1})), 409).await;
    let active = call(&router, &token, &next, Some(json!({"index":0})), 200).await;
    assert_eq!(active["round"]["text"], "Clue 0");
    assert_eq!(
        active["round"]["deadline"].as_i64().unwrap() - active["serverNow"].as_i64().unwrap(),
        ROUND_MS
    );
    assert!(!active.to_string().contains("Clue 1"));
    assert!(!active.to_string().contains("ocean"));
    let answer = format!("{path}/rounds/0/answer");
    for bad in [
        json!({}),
        json!({"answer":"ocean","points":100}),
        json!({"answer":"x".repeat(201)}),
    ] {
        call(&router, &token, &answer, Some(bad), 400).await;
    }
    let result = call(
        &router,
        &token,
        &answer,
        Some(json!({"answer":" OCEAN "})),
        200,
    )
    .await;
    assert_eq!(result["score"], 60);
    assert_eq!(result["depth"], 600);
    assert_eq!(result["results"][0]["tier"], "rare");
    assert_eq!(result["results"][0]["canonical"], "sea");
    let retry = call(&router, &token, &answer, Some(json!({"answer":null})), 200).await;
    assert_eq!(retry["results"], result["results"]);
    for index in 1..ROUND_COUNT {
        call(&router, &token, &next, Some(json!({"index":index})), 200).await;
        let path = format!("{path}/rounds/{index}/answer");
        call(&router, &token, &path, Some(json!({"answer":null})), 200).await;
    }
    let replay = call(&router, &token, "/api/attempts", Some(json!({})), 200).await;
    assert_eq!(replay["id"], attempt["id"]);
    assert_eq!(replay["status"], "completed");
    let board = call(&router, &token, "/api/leaderboard/daily", None, 200).await;
    assert_eq!(
        board["entries"],
        json!([{"name":"Diver","rank":1,"score":60,"depth":600,"isMe":true}])
    );
}

#[tokio::test]
async fn discord_login_checks_configured_guild_before_issuing_session() {
    for allowed in [false, true] {
        let discord = Router::new()
            .route(
                "/oauth2/token",
                post(async |form: String| {
                    assert!(form.contains("grant_type=authorization_code"));
                    assert!(form.contains("code=test-code"));
                    Json(json!({"access_token":"test-token"}))
                }),
            )
            .route(
                "/users/@me",
                get(async |headers: HeaderMap| {
                    assert_eq!(headers["authorization"], "Bearer test-token");
                    Json(json!({"id":"789","username":"Player"}))
                }),
            )
            .route(
                "/users/@me/guilds/456/member",
                get(move |headers: HeaderMap| async move {
                    assert_eq!(headers["authorization"], "Bearer test-token");
                    let status = if allowed {
                        StatusCode::OK
                    } else {
                        StatusCode::NOT_FOUND
                    };
                    (status, Json(json!({"nick":"New Diver"})))
                }),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let api = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move { axum::serve(listener, discord).await.unwrap() });
        let app = App {
            storage: Storage::connect("sqlite::memory:").await.unwrap(),
            auth: Arc::new(Auth::fixture(api)),
            discord_public_key: String::new(),
            activity_url: String::new(),
            discord_guild_id: String::new(),
            discord_bot_token: String::new(),
        };
        let router = router(app);
        call(
            &router,
            "",
            "/api/auth/dev",
            Some(json!({"name":"test"})),
            404,
        )
        .await;
        call(
            &router,
            "",
            "/api/auth/discord",
            Some(json!({"code":"test-code","guildId":"123"})),
            400,
        )
        .await;
        let response = call(
            &router,
            "",
            "/api/auth/discord",
            Some(json!({"code":"test-code"})),
            if allowed { 200 } else { 403 },
        )
        .await;
        if allowed {
            assert_eq!(response["user"]["name"], "New Diver");
            assert_eq!(response["accessToken"], "test-token");
            assert!(response["sessionToken"].is_string());
        } else {
            assert!(response.get("sessionToken").is_none());
            assert!(response.get("accessToken").is_none());
        }
        task.abort();
    }
}
