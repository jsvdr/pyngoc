use axum::body::Body;
use axum::extract::rejection::{FormRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Form, Query, Request};
use axum::http::{HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use serde::Deserialize;
use serde_json::json;

use crate::codegen::{ObjectCode, generate_object_code};
use crate::ir::{IRError, generate_ir};
use crate::lexer::tokenize;
use crate::page::{self, Analysis, Ir, Phase, Report, Shown};
use crate::parser::Parser;
use crate::semantic::SemanticAnalyzer;
use crate::symbols::SymbolTable;
use crate::tokens::Token;

// App: wires lexer -> parser -> semantic -> IR and serves the GUI.
// Anything from outside is untrusted: it is parsed as a form or rejected.
// The page is plain HTML filled by the server; there is no JavaScript.

const NOT_FOUND: &str = include_str!("../web/404.html");
const SECURITY_TXT: &str = include_str!("../web/security.txt");
const STYLE: &str = include_str!("../web/style.css");
const FAVICON: &str = include_str!("../web/favicon.svg");

/// Request body limit: a bigger form is answered with our 413 page.
const MAX_BODY: usize = 64 * 1024;

pub const MISSING_CODE: &str = "No code was provided for analysis.";
pub const TOO_DEEP: &str = "The program is nested too deeply to analyze.";
pub const TOO_LARGE: &str = "The request body is larger than 64 KB.";
pub const CANNOT_OBJECT: &str = "Cannot generate object code.";

// The page loads one stylesheet from this origin and posts a form back to it.
// 'none' by default means an injected <script>, <iframe> or remote image does
// not load; script-src 'none' is stated too, so a mistake elsewhere still
// cannot turn JavaScript back on.
const CONTENT_SECURITY_POLICY: &str = "default-src 'none'; script-src 'none'; style-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

pub fn app() -> Router {
    Router::new()
        .route("/", get(index).post(analyze))
        .route("/index.html", get(index))
        .route("/style.css", get(style))
        .route("/favicon.svg", get(favicon))
        .route("/.well-known/security.txt", get(security_txt))
        .route("/healthz", get(healthz))
        .fallback(not_found)
        // The form reader enforces this limit; a bigger body becomes our 413.
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .layer(middleware::from_fn(add_security_headers))
}

pub async fn serve(host: &str, port: u16) -> Result<(), Box<dyn std::error::Error>> {
    let address = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&address).await?;

    println!("Pyngo listening on http://{address}");

    axum::serve(listener, app()).await?;
    Ok(())
}

// A GET of the page or an asset may be revalidated by the browser. Anything
// that depends on a posted program (and the 404) stays out of the cache.
async fn add_security_headers(request: Request, next: Next) -> Response {
    let path = request.uri().path().to_string();
    let is_read = *request.method() == Method::GET || *request.method() == Method::HEAD;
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

    // The page and the static assets have no content hash, so they revalidate;
    // every answer that depends on the posted program stays out of the cache.
    let is_asset = path.ends_with(".css") || path.ends_with(".svg");
    let revalidate = is_read && (path == "/" || path == "/index.html" || is_asset);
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

fn page_response(status: StatusCode, report: Report) -> Response {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
        .body(Body::from(page::render(&report)))
        .expect("page response")
}

// The links in the header ask for an example with `?example=<slug>`; an
// unknown slug is not an error, it just opens the default program.
#[derive(Deserialize, Default)]
struct IndexQuery {
    #[serde(default)]
    example: String,
}

async fn index(query: Result<Query<IndexQuery>, QueryRejection>) -> Response {
    let requested = query
        .ok()
        .map(|Query(query)| query.example)
        .unwrap_or_default();
    let source = page::example(&requested).unwrap_or(page::DEFAULT_SOURCE);

    page_response(StatusCode::OK, Report::new(source))
}

async fn style() -> Response {
    static_response(STYLE, "text/css; charset=utf-8")
}

async fn favicon() -> Response {
    static_response(FAVICON, "image/svg+xml")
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

// The fields the page posts. `panels` and `analysis` are hidden inputs that
// remember which phases the user already asked for.
#[derive(Deserialize)]
struct PageForm {
    source: Option<String>,
    #[serde(default)]
    panels: String,
    #[serde(default)]
    analysis: String,
    #[serde(default)]
    action: String,
}

// One endpoint for every button: the form says which phase to add.
async fn analyze(form: Result<Form<PageForm>, FormRejection>) -> Response {
    let form = match form {
        Ok(Form(form)) => form,
        Err(rejection) => {
            let too_large = rejection.status() == StatusCode::PAYLOAD_TOO_LARGE;
            let (status, message) = if too_large {
                (StatusCode::PAYLOAD_TOO_LARGE, TOO_LARGE)
            } else {
                (StatusCode::BAD_REQUEST, MISSING_CODE)
            };

            return page_response(status, Report::error("", message));
        }
    };

    let Some(source) = form.source else {
        return page_response(StatusCode::BAD_REQUEST, Report::error("", MISSING_CODE));
    };

    let mut shown = Shown::from_fields(&form.panels, &form.analysis);
    shown.apply(&form.action);

    let report = match guarded(|| build_report(&source, shown)) {
        Ok(report) => report,
        Err(()) => Report::error(&source, TOO_DEEP),
    };

    page_response(StatusCode::OK, report)
}

// A panic in a phase is a bug, but the browser still gets a page instead of a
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

// Fill the panels the user asked for. Each one runs the same functions as the
// CLI, so the GUI and `pyngo build` can never disagree.
fn build_report(source: &str, shown: Shown) -> Report {
    let mut report = Report::new(source);
    report.shown = shown;

    let mut lexer_errors = Vec::new();

    if shown.tokens {
        match guarded(|| tokenize(source)) {
            Ok((tokens, errors)) => {
                report.tokens = tokens.iter().map(ToString::to_string).collect();
                lexer_errors = errors;
            }
            Err(()) => lexer_errors = vec![TOO_DEEP.to_string()],
        }
    }

    if let Some(phase) = shown.analysis {
        let checked = match phase {
            Phase::Parser => guarded(|| check_syntax(source)).map(|(ok, errors, _)| (ok, errors)),
            Phase::Semantic => {
                guarded(|| check_semantic(source)).map(|(ok, errors, _, _)| (ok, errors))
            }
        };

        report.analysis = Some(match checked {
            Ok((ok, lines)) => Analysis { ok, lines },
            Err(()) => Analysis {
                ok: false,
                lines: vec![TOO_DEEP.to_string()],
            },
        });
    } else if shown.tokens && !lexer_errors.is_empty() {
        // Clicking TOKENS on a broken program still explains the lexer error.
        report.analysis = Some(Analysis {
            ok: false,
            lines: lexer_errors,
        });
    }

    if shown.ir {
        report.ir = Some(build_ir(source));
    }

    if shown.object {
        report.object = Some(build_object(source));
    }

    report
}

fn build_ir(source: &str) -> Ir {
    let checked = match guarded(|| check_semantic(source)) {
        Ok(checked) => checked,
        Err(()) => return failed_ir(TOO_DEEP),
    };

    let (is_valid, errors, tokens, symbol_table) = checked;

    if !is_valid {
        return Ir {
            rows: Vec::new(),
            message: String::new(),
            errors,
        };
    }

    match guarded(|| generate_ir(&symbol_table, &tokens)) {
        Ok(Ok(rows)) => {
            let message = if rows.is_empty() {
                "No variables to generate.".to_string()
            } else {
                String::new()
            };

            Ir {
                rows,
                message,
                errors: Vec::new(),
            }
        }
        Ok(Err(IRError(error))) => failed_ir(&error),
        Err(()) => failed_ir(TOO_DEEP),
    }
}

fn failed_ir(error: &str) -> Ir {
    Ir {
        rows: Vec::new(),
        message: String::new(),
        errors: vec![error.to_string()],
    }
}

fn build_object(source: &str) -> ObjectCode {
    let checked = match guarded(|| check_semantic(source)) {
        Ok(checked) => checked,
        Err(()) => return failed_object(TOO_DEEP),
    };

    let (is_valid, errors, tokens, symbol_table) = checked;

    if !is_valid {
        return no_object(errors);
    }

    match guarded(|| generate_object_code(&tokens, &symbol_table)) {
        Ok(generated) if generated.ok => generated,
        Ok(generated) => no_object(generated.errors),
        Err(()) => failed_object(TOO_DEEP),
    }
}

// The panel must say that generation is impossible and show why.
// Concrete errors come first so they are read first; the notice goes last.
fn no_object(mut errors: Vec<String>) -> ObjectCode {
    errors.push(CANNOT_OBJECT.to_string());

    ObjectCode {
        ok: false,
        data: Vec::new(),
        code: Vec::new(),
        errors,
    }
}

fn failed_object(error: &str) -> ObjectCode {
    no_object(vec![error.to_string()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panicking_phase_is_caught() {
        assert!(guarded(|| panic!("synthetic phase panic")).is_err());
    }

    #[test]
    fn panels_are_read_from_the_hidden_fields() {
        let shown = Shown::from_fields("tokens,ir,unknown", "semantic");

        assert!(shown.tokens);
        assert!(shown.ir);
        assert!(!shown.object);
        assert_eq!(shown.analysis, Some(Phase::Semantic));
    }

    #[test]
    fn an_unknown_action_changes_nothing() {
        let mut shown = Shown::from_fields("tokens", "");

        shown.apply("nope");

        assert_eq!(shown.panels_field(), "tokens");
        assert_eq!(shown.analysis_field(), "");
    }
}
