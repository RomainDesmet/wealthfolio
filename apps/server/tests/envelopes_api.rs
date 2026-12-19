#![allow(clippy::unwrap_used, clippy::panic, reason = "test code")]
//! Account envelopes (`/api/v1/envelopes`): suggestion, confirmation, the
//! dated rules and the ceiling fill.
use std::{net::SocketAddr, time::Duration};

use axum::{
    body::{to_bytes, Body},
    http::{Request, StatusCode},
    Router,
};
use tempfile::tempdir;
use tower::ServiceExt;
use wealthfolio_server::{api::app_router, build_state, config::Config};

fn test_config(db_path: String, addons_root: String) -> Config {
    Config {
        listen_addr: "127.0.0.1:0".parse::<SocketAddr>().unwrap(),
        db_path,
        cors_allow: vec!["*".to_string()],
        request_timeout: Duration::from_secs(30),
        static_dir: "dist".to_string(),
        addons_root,
        raw_secret_key: vec![7; 32],
        secrets_encryption_key: [7; 32],
        database_key: [9; 32],
        db_encryption_required: false,
        auth: None,
        oidc: None,
        mcp_enabled: false,
        mcp_audit_enabled: true,
        mcp_allowed_hosts: None,
    }
}

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<serde_json::Value>,
) -> (StatusCode, serde_json::Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or_else(Body::empty, |body| Body::from(body.to_string())))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let value = serde_json::from_slice(&bytes).unwrap_or(serde_json::Value::Null);
    (status, value)
}

async fn create_account(app: &Router, name: &str, account_type: &str) -> String {
    let (status, account) = send(
        app,
        "POST",
        "/api/v1/accounts",
        Some(serde_json::json!({
            "name": name, "accountType": account_type, "currency": "EUR",
            "isDefault": false, "isActive": true, "trackingMode": "TRANSACTIONS"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{account}");
    account["id"].as_str().unwrap().to_string()
}

#[tokio::test]
async fn an_envelope_is_suggested_then_confirmed_and_its_rules_are_dated() {
    let temp_dir = tempdir().unwrap();
    let path = |name: &str| temp_dir.path().join(name).to_string_lossy().into_owned();
    let config = test_config(path("app.db"), path("addons"));
    let state = build_state(&config).await.unwrap();
    let app = app_router(state, &config).unwrap();

    let pea = create_account(&app, "Mon PEA", "SECURITIES").await;
    create_account(&app, "Visa", "CREDIT_CARD").await;

    let (status, list) = send(&app, "GET", "/api/v1/envelopes", None).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let rows = list.as_array().unwrap();
    assert_eq!(rows.len(), 1, "a credit card holds no envelope: {list}");
    assert_eq!(rows[0]["envelope"], serde_json::Value::Null);
    assert_eq!(rows[0]["suggestion"]["envelopeType"], "PEA");
    assert_eq!(rows[0]["suggestion"]["confidence"], "NAME");

    let (status, saved) = send(
        &app,
        "PUT",
        &format!("/api/v1/envelopes/accounts/{pea}"),
        Some(serde_json::json!({
            "envelopeType": "PEA", "openingDate": "2020-03-12",
            "fees": { "custodyFeePct": 0.2 }
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["envelope"]["envelopeType"], "PEA");
    assert_eq!(saved["envelope"]["fees"]["custodyFeePct"], 0.2);
    assert_eq!(saved["fill"]["ceiling"], 150000.0);
    assert_eq!(saved["fill"]["currency"], "EUR");
    assert_eq!(saved["seniority"]["milestone"]["years"], 5);
    assert_eq!(saved["seniority"]["milestone"]["date"], "2025-03-12");

    // A date in the future is refused.
    let (status, refused) = send(
        &app,
        "PUT",
        &format!("/api/v1/envelopes/accounts/{pea}"),
        Some(serde_json::json!({ "envelopeType": "PEA", "openingDate": "2999-01-01" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let (status, rules) = send(&app, "GET", "/api/v1/envelopes/rules", None).await;
    assert_eq!(status, StatusCode::OK);
    let seeded = rules.as_array().unwrap().len();
    assert!(seeded >= 11, "{rules}");

    let (status, rules) = send(
        &app,
        "PUT",
        "/api/v1/envelopes/rules",
        Some(serde_json::json!({
            "effectiveFrom": "2026-06-01",
            "rules": [{ "envelopeType": "PEA", "kind": "DEPOSIT_CEILING", "value": 160000 }]
        })),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{rules}");
    assert_eq!(rules.as_array().unwrap().len(), seeded + 1);
    let (_, overview) = send(
        &app,
        "GET",
        &format!("/api/v1/envelopes/accounts/{pea}"),
        None,
    )
    .await;
    assert_eq!(
        overview["fill"]["ceiling"], 160000.0,
        "the latest dated rule applies"
    );

    let (status, rules) = send(&app, "DELETE", "/api/v1/envelopes/rules/2026-06-01", None).await;
    assert_eq!(status, StatusCode::OK, "{rules}");
    assert_eq!(rules.as_array().unwrap().len(), seeded);

    let (status, _) = send(
        &app,
        "DELETE",
        &format!("/api/v1/envelopes/accounts/{pea}"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, overview) = send(
        &app,
        "GET",
        &format!("/api/v1/envelopes/accounts/{pea}"),
        None,
    )
    .await;
    assert_eq!(overview["envelope"], serde_json::Value::Null);
}
