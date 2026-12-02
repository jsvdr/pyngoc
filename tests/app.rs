// HTTP surface tests: the headers and the limits the browser depends on.

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use pyngo::app::{TOO_LARGE, app};

async fn send(method: &str, uri: &str, body: Option<Value>) -> (StatusCode, HeaderMap, Value) {
    let mut builder = Request::builder().method(method).uri(uri);

    let request_body = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };

    let response = app()
        .oneshot(builder.body(request_body).expect("request"))
        .await
        .expect("response");

    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);

    (status, headers, value)
}

async fn send_raw(method: &str, uri: &str) -> (StatusCode, HeaderMap, String) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .expect("request");

    let response = app().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let bytes = response
        .into_body()
        .collect()
        .await
        .expect("body")
        .to_bytes();

    (
        status,
        headers,
        String::from_utf8(bytes.to_vec()).expect("utf-8"),
    )
}

#[tokio::test]
async fn index_is_served_with_a_content_security_policy() {
    let (status, headers, _) = send("GET", "/", None).await;

    assert_eq!(status, StatusCode::OK);

    let content_type = headers.get(header::CONTENT_TYPE).unwrap().to_str().unwrap();
    assert!(content_type.starts_with("text/html"));

    let policy = headers
        .get("content-security-policy")
        .unwrap()
        .to_str()
        .unwrap();

    assert!(policy.contains("default-src 'none'"));
    assert!(policy.contains("script-src 'self'"));
    assert!(policy.contains("frame-ancestors 'none'"));
    // An injected inline handler must not be allowed to run.
    assert!(!policy.contains("'unsafe-inline'"));
}

#[tokio::test]
async fn static_files_are_allowed_by_the_policy() {
    let (status, script_headers, _) = send("GET", "/script.js", None).await;
    let (_, index_headers, _) = send("GET", "/", None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        script_headers.get("content-security-policy").unwrap(),
        index_headers.get("content-security-policy").unwrap()
    );
}

#[tokio::test]
async fn every_response_carries_the_hardening_headers() {
    for name in [
        "cross-origin-opener-policy",
        "cross-origin-resource-policy",
        "permissions-policy",
        "referrer-policy",
        "strict-transport-security",
        "x-content-type-options",
        "x-frame-options",
        "x-permitted-cross-domain-policies",
    ] {
        for path in ["/", "/healthz", "/script.js"] {
            let (_, headers, _) = send("GET", path, None).await;
            assert!(headers.get(name).is_some(), "{path} missing {name}");
        }
    }
}

#[tokio::test]
async fn analysis_answers_are_not_cached() {
    let (status, headers, _) = send("POST", "/tokens", Some(json!({"source": "int a = 1;"}))).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers.get(header::CACHE_CONTROL).unwrap(), "no-store");
}

#[tokio::test]
async fn the_page_and_assets_revalidate() {
    for path in ["/", "/index.html", "/style.css", "/script.js"] {
        let (_, headers, _) = send_raw("GET", path).await;

        assert_eq!(
            headers.get(header::CACHE_CONTROL).unwrap(),
            "no-cache",
            "{path}"
        );
    }
}

#[tokio::test]
async fn missing_source_is_a_json_400() {
    let (status, _, value) = send("POST", "/tokens", Some(json!({"nope": 1}))).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        value["errors"],
        json!(["No code was provided for analysis."])
    );
}

#[tokio::test]
async fn a_body_over_the_limit_is_a_json_413() {
    let over_limit = "a".repeat(64 * 1024 + 1);
    let (status, _, value) = send("POST", "/tokens", Some(json!({"source": over_limit}))).await;

    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert_eq!(value["errors"], json!([TOO_LARGE]));
}

#[tokio::test]
async fn deep_nesting_is_a_syntax_error_not_a_crash() {
    let depth = 20_000;
    let source = format!("{{ int a = {}1{}; }}", "(".repeat(depth), ")".repeat(depth));
    let (status, _, body) = send("POST", "/parser", Some(json!({"source": source}))).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ok"], false);

    let errors = body["errors"].as_array().unwrap();
    assert!(
        errors
            .last()
            .unwrap()
            .as_str()
            .unwrap()
            .ends_with("The program is nested too deeply.")
    );
}

#[tokio::test]
async fn security_txt_follows_rfc_9116() {
    let (status, headers, body) = send_raw("GET", "/.well-known/security.txt").await;

    assert_eq!(status, StatusCode::OK);

    let content_type = headers.get(header::CONTENT_TYPE).unwrap().to_str().unwrap();
    assert!(content_type.starts_with("text/plain"));

    // Contact and Expires are required; Policy is where the details live.
    assert!(body.contains("Contact: "));
    assert!(body.contains("Expires: "));
    assert!(body.contains("Policy: "));
}

#[tokio::test]
async fn unknown_paths_are_a_noindex_404_page() {
    let (status, headers, body) = send_raw("GET", "/does-not-exist").await;

    assert_eq!(status, StatusCode::NOT_FOUND);

    let content_type = headers.get(header::CONTENT_TYPE).unwrap().to_str().unwrap();
    assert!(content_type.starts_with("text/html"));

    assert_eq!(headers.get("x-robots-tag").unwrap(), "noindex");
    assert!(headers.get("content-security-policy").is_some());
    assert_eq!(headers.get(header::CACHE_CONTROL).unwrap(), "no-store");

    assert!(body.contains("noindex"));
    // Links are absolute so the page works from any depth.
    assert!(body.contains("href=\"/\""));
    assert!(body.contains("href=\"/style.css\""));
}

#[tokio::test]
async fn healthz_reports_ok() {
    let (status, _, value) = send("GET", "/healthz", None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(value, json!({"status": "ok"}));
}

#[tokio::test]
async fn object_endpoint_returns_data_and_code() {
    let (status, _, value) = send(
        "POST",
        "/object",
        Some(json!({"source": "{ int a = 1; print ( a ); }"})),
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], true);
    assert_eq!(value["data"][0]["text"], "a : int");
    assert_eq!(value["code"][0]["hex"], "B8 01 00");
    assert_eq!(value["errors"], json!([]));
}

#[tokio::test]
async fn ir_endpoint_reports_a_type_error() {
    let (status, _, value) =
        send("POST", "/ir", Some(json!({"source": "{ int a = true; }"}))).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], false);
    assert_eq!(
        value["errors"],
        json!(["Line 1: TYPE ERROR: Variable 'a' is int, but got bool."])
    );
}
