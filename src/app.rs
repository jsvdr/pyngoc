use axum::body::{Body, to_bytes};
use axum::extract::{DefaultBodyLimit, Request};
use axum::http::{HeaderName, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde_json::{Value, json};

use crate::codegen::generate_object_code;
use crate::ir::{IRError, generate_ir};
use crate::lexer::tokenize;
use crate::parser::Parser;
use crate::semantic::SemanticAnalyzer;
use crate::symbols::SymbolTable;
use crate::tokens::Token;

// App: wires lexer -> parser -> semantic -> IR and serves the GUI.
// Anything from outside is untrusted: check it with JSON parsing or return 400.

const INDEX: &str = include_str!("../web/index.html");
const NOT_FOUND: &str = include_str!("../web/404.html");
const SCRIPT: &str = include_str!("../web/script.js");
const SECURITY_TXT: &str = include_str!("../web/security.txt");
const STYLE: &str = include_str!("../web/style.css");

/// Homemade anti-DoS limit: reject giant POST bodies with 413.
const MAX_BODY: usize = 64 * 1024;

pub const MISSING_CODE: &str = "No code was provided for analysis.";
pub const TOO_DEEP: &str = "The program is nested too deeply to analyze.";
pub const TOO_LARGE: &str = "The request body is larger than 64 KB.";

// The page loads one script and one stylesheet from this origin and talks to
// itself with fetch(): nothing else has to be allowed. 'none' by default means
// an injected <script>, <iframe> or remote image simply does not run.
const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

pub fn app() -> Router {
    Router::new()
        .route("/", get(index))
        .route("/index.html", get(index))
        .route("/script.js", get(script))
        .route("/style.css", get(style))
        .route("/.well-known/security.txt", get(security_txt))
        .route("/healthz", get(healthz))
        .route("/tokens", post(tokens_endpoint))
        .route("/parser", post(parser_endpoint))
        .route("/semantic", post(semantic_endpoint))
        .route("/ir", post(ir_endpoint))
        .route("/object", post(object_endpoint))
        .fallback(not_found)
        // We enforce 64 KB ourselves so the rejection is JSON, not plain text.
        .layer(DefaultBodyLimit::disable())
        .layer(middleware::from_fn(add_security_headers))
}

pub async fn serve(host: &str, port: u16) -> Result<(), Box<dyn std::error::Error>> {
    let address = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&address).await?;

    println!("Pyngo listening on http://{address}");

    axum::serve(listener, app()).await?;
    Ok(())
}

// A request path that is not the page or a static asset is an analysis answer:
// do not keep it in a cache.
async fn add_security_headers(request: Request, next: Next) -> Response {
    let path = request.uri().path().to_string();
    let mut response = next.run(request).await;
    let headers = response.headers_mut();

    headers.insert(
        HeaderName::from_static("content-security-policy"),
        HeaderValue::from_static(CONTENT_SECURITY_POLICY),
    );
    headers.insert(
        HeaderName::from_static("cross-origin-opener-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("same-origin"),
    );
    headers.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static(
            "accelerometer=(), camera=(), geolocation=(), gyroscope=(), magnetometer=(), microphone=(), payment=(), usb=()",
        ),
    );
    headers.insert(
        HeaderName::from_static("referrer-policy"),
        HeaderValue::from_static("no-referrer"),
    );
    // Two years is safe here; includeSubDomains and preload are a decision
    // for the domain owner, not for this app.
    headers.insert(
        HeaderName::from_static("strict-transport-security"),
        HeaderValue::from_static("max-age=63072000"),
    );
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        HeaderName::from_static("x-frame-options"),
        HeaderValue::from_static("DENY"),
    );
    headers.insert(
        HeaderName::from_static("x-permitted-cross-domain-policies"),
        HeaderValue::from_static("none"),
    );

    // The page and the assets have no content hash, so they revalidate; every
    // answer that depends on the posted program stays out of the cache.
    let revalidate =
        path == "/" || path == "/index.html" || path.ends_with(".css") || path.ends_with(".js");
    let cache = if revalidate { "no-cache" } else { "no-store" };

    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));

    response
}

fn static_response(body: &'static str, content_type: &'static str) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .body(Body::from(body))
        .expect("static response")
}

async fn index() -> Response {
    static_response(INDEX, "text/html; charset=utf-8")
}

async fn script() -> Response {
    static_response(SCRIPT, "text/javascript; charset=utf-8")
}

async fn style() -> Response {
    static_response(STYLE, "text/css; charset=utf-8")
}

async fn security_txt() -> Response {
    static_response(SECURITY_TXT, "text/plain; charset=utf-8")
}

async fn healthz() -> Response {
    Json(json!({"status": "ok"})).into_response()
}

// A plain 404: noindex, absolute links, and the same headers as the rest.
async fn not_found() -> Response {
    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .header("x-robots-tag", "noindex")
        .body(Body::from(NOT_FOUND))
        .expect("404 response")
}

enum SourceRead {
    Missing,
    TooLarge,
    Source(String),
}

// It comes from the browser and may be broken: Missing if there is no source text.
async fn read_source(body: Body) -> SourceRead {
    let bytes = match to_bytes(body, MAX_BODY).await {
        Ok(bytes) => bytes,
        Err(_) => return SourceRead::TooLarge,
    };

    let data: Value = match serde_json::from_slice(&bytes) {
        Ok(data) => data,
        Err(_) => return SourceRead::Missing,
    };

    match data.get("source").and_then(Value::as_str) {
        Some(source) => SourceRead::Source(source.to_string()),
        None => SourceRead::Missing,
    }
}

// A panic in a phase is a bug, but the browser still gets JSON instead of a
// dropped connection. The parser has a depth guard; this is the last resort.
fn guarded<T>(operation: impl FnOnce() -> T) -> Result<T, ()> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(operation)).map_err(|_| ())
}

// Lexer + parser. If one phase fails, the next one does not run.
pub fn check_syntax(source: &str) -> (bool, Vec<String>, Vec<Token>) {
    let (tokens, errors) = tokenize(source);

    if !errors.is_empty() {
        return (false, errors, tokens);
    }

    let (is_valid, errors) = Parser::new(tokens.clone()).analyze();

    (is_valid, errors, tokens)
}

// Lexer + parser + semantic. Also returns the type table.
pub fn check_semantic(source: &str) -> (bool, Vec<String>, Vec<Token>, SymbolTable) {
    let (is_valid, errors, tokens) = check_syntax(source);

    if !is_valid {
        return (false, errors, tokens, SymbolTable::new());
    }

    let mut type_checker = SemanticAnalyzer::new(tokens.clone());
    let (is_valid, errors) = type_checker.analyze();

    (is_valid, errors, tokens, type_checker.symbol_table)
}

// LEXER
async fn tokens_endpoint(body: Body) -> Response {
    match read_source(body).await {
        SourceRead::TooLarge => (
            StatusCode::PAYLOAD_TOO_LARGE,
            Json(json!({"ok": false, "errors": [TOO_LARGE]})),
        )
            .into_response(),
        SourceRead::Missing => (
            StatusCode::BAD_REQUEST,
            Json(json!({"tokens": [], "errors": [MISSING_CODE]})),
        )
            .into_response(),
        SourceRead::Source(source) => match guarded(|| tokenize(&source)) {
            Ok((token_list, error_list)) => {
                let tokens: Vec<String> = token_list.iter().map(ToString::to_string).collect();

                Json(json!({"tokens": tokens, "errors": error_list})).into_response()
            }
            Err(()) => too_deep_response(),
        },
    }
}

// PARSER
async fn parser_endpoint(body: Body) -> Response {
    match read_source(body).await {
        SourceRead::TooLarge => too_large_response(),
        SourceRead::Missing => missing_response(),
        SourceRead::Source(source) => match guarded(|| check_syntax(&source)) {
            Ok((is_valid, errors, _)) => {
                Json(json!({"ok": is_valid, "errors": errors})).into_response()
            }
            Err(()) => too_deep_response(),
        },
    }
}

// SEMANTIC
async fn semantic_endpoint(body: Body) -> Response {
    match read_source(body).await {
        SourceRead::TooLarge => too_large_response(),
        SourceRead::Missing => missing_response(),
        SourceRead::Source(source) => match guarded(|| check_semantic(&source)) {
            Ok((is_valid, errors, _, _)) => {
                Json(json!({"ok": is_valid, "errors": errors})).into_response()
            }
            Err(()) => too_deep_response(),
        },
    }
}

// INTERMEDIATE CODE
async fn ir_endpoint(body: Body) -> Response {
    match read_source(body).await {
        SourceRead::TooLarge => too_large_response(),
        SourceRead::Missing => {
            no_ir_response(vec![MISSING_CODE.to_string()], StatusCode::BAD_REQUEST)
        }
        SourceRead::Source(source) => {
            let (is_valid, errors, token_list, symbol_table) =
                match guarded(|| check_semantic(&source)) {
                    Ok(checked) => checked,
                    Err(()) => return too_deep_response(),
                };

            if !is_valid {
                return no_ir_response(errors, StatusCode::OK);
            }

            let generated = match guarded(|| generate_ir(&symbol_table, &token_list)) {
                Ok(generated) => generated,
                Err(()) => return too_deep_response(),
            };

            match generated {
                Ok(rows) => {
                    let message = if rows.is_empty() {
                        "No variables to generate."
                    } else {
                        ""
                    };

                    Json(json!({
                        "ok": true,
                        "rows": rows,
                        "message": message,
                        "errors": [],
                    }))
                    .into_response()
                }
                Err(IRError(error)) => no_ir_response(vec![error], StatusCode::OK),
            }
        }
    }
}

// OBJECT CODE
async fn object_endpoint(body: Body) -> Response {
    match read_source(body).await {
        SourceRead::TooLarge => too_large_response(),
        SourceRead::Missing => {
            no_object_response(vec![MISSING_CODE.to_string()], StatusCode::BAD_REQUEST)
        }
        SourceRead::Source(source) => {
            let (is_valid, errors, token_list, symbol_table) =
                match guarded(|| check_semantic(&source)) {
                    Ok(checked) => checked,
                    Err(()) => return too_deep_response(),
                };

            if !is_valid {
                return no_object_response(errors, StatusCode::OK);
            }

            let generated = match guarded(|| generate_object_code(&token_list, &symbol_table)) {
                Ok(generated) => generated,
                Err(()) => return too_deep_response(),
            };

            if !generated.ok {
                return no_object_response(generated.errors, StatusCode::OK);
            }

            Json(json!({
                "ok": true,
                "data": generated.data,
                "code": generated.code,
                "errors": [],
            }))
            .into_response()
        }
    }
}

fn too_deep_response() -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"ok": false, "errors": [TOO_DEEP]})),
    )
        .into_response()
}

fn missing_response() -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({"ok": false, "errors": [MISSING_CODE]})),
    )
        .into_response()
}

fn too_large_response() -> Response {
    (
        StatusCode::PAYLOAD_TOO_LARGE,
        Json(json!({"ok": false, "errors": [TOO_LARGE]})),
    )
        .into_response()
}

fn no_ir_response(error_list: Vec<String>, status: StatusCode) -> Response {
    (
        status,
        Json(json!({
            "ok": false,
            "rows": [],
            "message": "",
            "errors": error_list,
        })),
    )
        .into_response()
}

// The panel must say that generation is impossible and show why.
// Concrete errors come first so they are read first; the notice goes last.
fn no_object_response(mut error_list: Vec<String>, status: StatusCode) -> Response {
    error_list.push("Cannot generate object code.".to_string());

    (
        status,
        Json(json!({
            "ok": false,
            "data": [],
            "code": [],
            "errors": error_list,
        })),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use axum::body::to_bytes;

    use super::*;

    #[test]
    fn a_panicking_phase_is_caught() {
        assert!(guarded(|| panic!("synthetic phase panic")).is_err());
    }

    #[tokio::test]
    async fn a_panicking_phase_is_a_json_400() {
        let response = too_deep_response();

        assert_eq!(response.status(), StatusCode::BAD_REQUEST);

        let body = to_bytes(response.into_body(), 1024).await.expect("body");
        let value: Value = serde_json::from_slice(&body).expect("JSON");

        assert_eq!(value["ok"], false);
        assert_eq!(value["errors"], json!([TOO_DEEP]));
    }
}
