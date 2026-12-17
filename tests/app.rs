// HTTP surface tests: the headers, the limits and the server-rendered page.

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode, header};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;

use pyngo::app::{MISSING_CODE, TOO_LARGE, app};

const FORM: &str = "application/x-www-form-urlencoded";

// The same encoding a browser uses for <form method="post">.
fn encode(text: &str) -> String {
    let mut encoded = String::new();

    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                encoded.push(byte as char);
            }
            b' ' => encoded.push('+'),
            _ => encoded.push_str(&format!("%{byte:02X}")),
        }
    }

    encoded
}

async fn send(
    method: &str,
    uri: &str,
    content_type: Option<&str>,
    body: &str,
) -> (StatusCode, HeaderMap, String) {
    let mut builder = Request::builder().method(method).uri(uri);

    if let Some(content_type) = content_type {
        builder = builder.header(header::CONTENT_TYPE, content_type);
    }

    let request = builder.body(Body::from(body.to_string())).expect("request");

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

// The same encoding a browser uses for <form method="post">.
fn form(pairs: &[(&str, &str)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| format!("{}={}", encode(key), encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

async fn post(pairs: &[(&str, &str)]) -> (StatusCode, HeaderMap, String) {
    send("POST", "/", Some(FORM), &form(pairs)).await
}

fn content_type(headers: &HeaderMap) -> String {
    headers
        .get(header::CONTENT_TYPE)
        .expect("content type")
        .to_str()
        .expect("ascii")
        .to_string()
}

#[tokio::test]
async fn index_is_served_with_a_content_security_policy() {
    let (status, headers, _) = send("GET", "/", None, "").await;

    assert_eq!(status, StatusCode::OK);
    assert!(content_type(&headers).starts_with("text/html"));

    let policy = headers
        .get("content-security-policy")
        .unwrap()
        .to_str()
        .unwrap();

    assert!(policy.contains("default-src 'none'"));
    assert!(policy.contains("script-src 'none'"));
    assert!(policy.contains("form-action 'self'"));
    assert!(policy.contains("frame-ancestors 'none'"));
    // An injected inline handler must not be allowed to run.
    assert!(!policy.contains("'unsafe-inline'"));
}

#[tokio::test]
async fn the_page_is_a_plain_form_without_javascript() {
    let (_, _, body) = send("GET", "/", None, "").await;

    assert!(body.contains("<form class=\"app\" method=\"post\" action=\"/\">"));
    assert!(body.contains("name=\"action\" value=\"tokens\""));
    assert!(body.contains("name=\"source\""));
    assert!(!body.contains("<script"));
    assert!(!body.contains("onclick"));
    assert!(!body.contains("style=\""));
}

#[tokio::test]
async fn the_stylesheet_is_served_with_the_same_policy() {
    let (status, style_headers, _) = send("GET", "/style.css", None, "").await;
    let (_, index_headers, _) = send("GET", "/", None, "").await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        style_headers.get("content-security-policy").unwrap(),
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
        for path in [
            "/",
            "/healthz",
            "/style.css",
            "/favicon.svg",
            "/.well-known/security.txt",
            "/does-not-exist",
        ] {
            let (_, headers, _) = send("GET", path, None, "").await;
            assert!(headers.get(name).is_some(), "{path} missing {name}");
        }
    }
}

#[tokio::test]
async fn get_revalidates_and_post_does_not() {
    let (_, headers, _) = send("GET", "/", None, "").await;
    assert_eq!(headers.get(header::CACHE_CONTROL).unwrap(), "no-cache");

    let (_, headers, _) = send("GET", "/style.css", None, "").await;
    assert_eq!(headers.get(header::CACHE_CONTROL).unwrap(), "no-cache");

    let (_, headers, _) = send("GET", "/favicon.svg", None, "").await;
    assert_eq!(headers.get(header::CACHE_CONTROL).unwrap(), "no-cache");

    let (_, headers, _) = post(&[("source", "{ int a = 1; }"), ("action", "tokens")]).await;
    assert_eq!(headers.get(header::CACHE_CONTROL).unwrap(), "no-store");
}

#[tokio::test]
async fn tokens_are_rendered_in_the_page() {
    let (status, _, body) = post(&[("source", "{ int a = 1; }"), ("action", "tokens")]).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("&lt;TKN INT int&gt;"));
    assert!(body.contains("&lt;TKN ID a&gt;"));
    assert!(body.contains("name=\"panels\" value=\"tokens\""));
}

#[tokio::test]
async fn parser_reports_syntax_ok() {
    let (status, _, body) = post(&[("source", "{ int a = 1; }"), ("action", "parser")]).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Syntax OK"));
    assert!(body.contains("class=\"ok\""));
    assert!(body.contains("name=\"analysis\" value=\"parser\""));
}

#[tokio::test]
async fn semantic_reports_a_type_error() {
    let (status, _, body) = post(&[("source", "{ int a = true; }"), ("action", "semantic")]).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("Line 1: TYPE ERROR: Variable &#39;a&#39; is int, but got bool."));
    assert!(body.contains("class=\"error\""));
    assert!(body.contains("name=\"analysis\" value=\"semantic\""));
}

#[tokio::test]
async fn ir_rows_are_rendered() {
    let (status, _, body) = post(&[("source", "{ int a = 1; }"), ("action", "ir")]).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("<td>a</td>"));
    assert!(body.contains("name=\"panels\" value=\"ir\""));
}

#[tokio::test]
async fn object_rows_are_rendered() {
    let (status, _, body) = post(&[
        ("source", "{ int a = 1; print ( a ); }"),
        ("action", "object"),
    ])
    .await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("B8 01 00"));
    assert!(body.contains("a : int"));
    assert!(body.contains("name=\"panels\" value=\"object\""));
}

#[tokio::test]
async fn source_text_is_escaped() {
    let source = "</textarea><script>alert(1)</script>";
    let (status, _, body) = post(&[("source", source), ("action", "tokens")]).await;

    assert_eq!(status, StatusCode::OK);
    assert!(!body.contains("<script>alert"));
    assert!(body.contains("&lt;/textarea&gt;"));
}

#[tokio::test]
async fn a_body_over_the_limit_is_a_413() {
    let source = "a".repeat(64 * 1024 + 1);
    let body = form(&[("source", source.as_str()), ("action", "tokens")]);
    let (status, _, page) = send("POST", "/", Some(FORM), &body).await;

    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    assert!(page.contains(TOO_LARGE));
}

#[tokio::test]
async fn missing_source_is_a_400() {
    let (status, _, body) = post(&[("action", "tokens")]).await;

    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body.contains(MISSING_CODE));
}

#[tokio::test]
async fn deep_nesting_is_a_syntax_error_not_a_crash() {
    // The parser gives up after 200 nested parentheses; this is far past it
    // and still small enough to fit in a 64 KB form body.
    let depth = 1_000;
    let source = format!("{{ int a = {}1{}; }}", "(".repeat(depth), ")".repeat(depth));
    let (status, _, body) = post(&[("source", source.as_str()), ("action", "parser")]).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("The program is nested too deeply."));
}

#[tokio::test]
async fn previous_panels_stay_shown() {
    let (status, _, body) = post(&[
        ("source", "{ int a = 1; }"),
        ("panels", "tokens"),
        ("action", "parser"),
    ])
    .await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("&lt;TKN INT int&gt;"));
    assert!(body.contains("Syntax OK"));
    assert!(body.contains("name=\"panels\" value=\"tokens\""));
}

#[tokio::test]
async fn unknown_state_is_ignored() {
    let (status, _, body) = post(&[
        ("source", "{ int a = 1; }"),
        ("panels", "tokens,evil"),
        ("analysis", "evil"),
        ("action", "bogus"),
    ])
    .await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("&lt;TKN INT int&gt;"));
    assert!(body.contains("name=\"analysis\" value=\"\""));
}

#[tokio::test]
async fn security_txt_follows_rfc_9116() {
    let (status, headers, body) = send("GET", "/.well-known/security.txt", None, "").await;

    assert_eq!(status, StatusCode::OK);
    assert!(content_type(&headers).starts_with("text/plain"));

    // Contact and Expires are required; Policy is where the details live.
    assert!(body.contains("Contact: "));
    assert!(body.contains("Expires: "));
    assert!(body.contains("Policy: "));
}

#[tokio::test]
async fn unknown_paths_are_a_noindex_404_page() {
    let (status, headers, body) = send("GET", "/does-not-exist", None, "").await;

    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(content_type(&headers).starts_with("text/html"));

    assert_eq!(headers.get("x-robots-tag").unwrap(), "noindex");
    assert!(headers.get("content-security-policy").is_some());
    assert_eq!(headers.get(header::CACHE_CONTROL).unwrap(), "no-store");

    assert!(body.contains("noindex"));
    // Links are absolute so the page works from any depth.
    assert!(body.contains("href=\"/\""));
    assert!(body.contains("href=\"/style.css\""));
    assert!(body.contains("class=\"brand-mark not-found-mark\""));
    assert!(body.contains("href=\"/?example=loop\""));
}

#[tokio::test]
async fn an_example_link_loads_its_program() {
    let (status, _, body) = send("GET", "/?example=loop", None, "").await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("while (i &lt; 3)"));
    assert!(body.contains("class=\"example\" href=\"/?example=loop\""));
}

#[tokio::test]
async fn an_unknown_example_falls_back_to_the_default_program() {
    let (status, _, body) = send("GET", "/?example=missing", None, "").await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("int c = a @ b;"));
}

#[tokio::test]
async fn the_page_marks_the_open_panel_and_its_status() {
    let (status, _, body) = post(&[("source", "{ int a = 1; }"), ("action", "parser")]).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("analysis-button is-active"));
    assert!(body.contains("aria-pressed=\"true\""));
    assert!(body.contains("badge badge-ok"));
    assert!(body.contains("Press IR to build the intermediate representation."));
}

#[tokio::test]
async fn run_all_opens_every_panel() {
    let (status, _, body) =
        post(&[("source", "{ int a = 1; print ( a ); }"), ("action", "all")]).await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("&lt;TKN INT int&gt;"));
    assert!(body.contains("Semantic OK"));
    assert!(body.contains("<td>a</td>"));
    assert!(body.contains("B8 01 00"));
    assert!(body.contains("name=\"panels\" value=\"tokens,ir,object\""));
    assert!(body.contains("name=\"analysis\" value=\"semantic\""));
}

#[tokio::test]
async fn the_syntax_cheatsheet_and_run_all_are_in_the_page() {
    let (_, _, body) = send("GET", "/", None, "").await;

    assert!(body.contains("name=\"action\" value=\"all\""));
    assert!(body.contains("<details class=\"cheatsheet\">"));
    assert!(body.contains("Language cheat sheet"));
    assert!(body.contains("<code>@</code> add"));
    assert!(body.contains("scope=\"col\""));
    assert!(body.contains("Scroll sideways to see the HEX bytes."));
}

#[tokio::test]
async fn the_page_has_labels_captions_and_a_skip_link() {
    let (_, _, body) = send("GET", "/", None, "").await;

    assert!(body.contains("class=\"skip-link\" href=\"#source\""));
    assert!(body.contains("for=\"source\""));
    assert!(body.contains("for=\"tokens\""));
    assert!(body.contains("for=\"errors\""));
    assert!(body.contains("aria-live=\"polite\""));
    assert!(body.contains("aria-controls=\"tokens\""));
    assert!(body.contains("aria-controls=\"errors\""));
    assert!(body.contains("<caption class=\"sr-only\">"));
}

#[tokio::test]
async fn the_favicon_is_served_as_svg() {
    let (status, headers, body) = send("GET", "/favicon.svg", None, "").await;

    assert_eq!(status, StatusCode::OK);
    assert!(content_type(&headers).starts_with("image/svg+xml"));
    assert!(body.contains("<svg"));
}

#[tokio::test]
async fn the_stylesheet_stacks_the_panels_on_narrow_screens() {
    let (status, _, body) = send("GET", "/style.css", None, "").await;

    assert_eq!(status, StatusCode::OK);
    assert!(body.contains("@media (max-width: 1279px)"));
    assert!(body.contains("flex-direction: column"));
}

#[tokio::test]
async fn healthz_reports_ok() {
    let (status, _, body) = send("GET", "/healthz", None, "").await;

    assert_eq!(status, StatusCode::OK);

    let value: Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(value, json!({"status": "ok"}));
}
