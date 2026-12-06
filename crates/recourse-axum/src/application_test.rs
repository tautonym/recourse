//! Application error rendering when Recourse wraps the assembled router.

use axum::{
    Router,
    body::{Body, to_bytes},
    response::Response,
    routing::get,
};
use http::{HeaderValue, Request, StatusCode, header::CONTENT_LENGTH};
use recourse::diagnostic::NoEvidence;
use tower::{Layer, ServiceExt};

use super::{
    ProblemContext, RecourseLayer, defer_failure,
    layer_test::{CountingReports, Internal, Missing, TestCatalog, catalog},
};

#[tokio::test]
async fn wrapping_the_router_renders_head_with_the_problem_length_and_no_body() {
    async fn deferred_missing() -> Response {
        let mut response = defer_failure(|context: &ProblemContext<TestCatalog>| {
            context.problem::<Missing>(NoEvidence)
        });
        response
            .headers_mut()
            .insert("x-test", HeaderValue::from_static("preserved"));
        response
    }

    let layer = RecourseLayer::builder(catalog())
        .internal::<Internal>()
        .discard_faults()
        .build()
        .unwrap_or_else(|error| panic!("test layer must build: {error}"));
    let router = Router::new().route("/missing", get(deferred_missing));
    let service = layer.layer(router);
    let request = |method| {
        Request::builder()
            .method(method)
            .uri("/missing")
            .header("x-request-id", "one-request")
            .body(Body::empty())
            .unwrap_or_else(|error| panic!("test request must build: {error}"))
    };
    let get = service
        .clone()
        .oneshot(request(http::Method::GET))
        .await
        .unwrap_or_else(|error| match error {});
    let head = service
        .oneshot(request(http::Method::HEAD))
        .await
        .unwrap_or_else(|error| match error {});

    assert_eq!(head.status(), StatusCode::NOT_FOUND);
    assert_eq!(head.headers()["x-test"], "preserved");
    assert_eq!(head.headers(), get.headers());
    let get_length = get.headers()[CONTENT_LENGTH].clone();
    let get_body = to_bytes(get.into_body(), 4096)
        .await
        .unwrap_or_else(|error| panic!("test GET body must be readable: {error}"));
    assert_eq!(get_length, HeaderValue::from(get_body.len()));
    let head_body = to_bytes(head.into_body(), 4096)
        .await
        .unwrap_or_else(|error| panic!("test HEAD body must be readable: {error}"));
    assert!(head_body.is_empty());
}

#[tokio::test]
async fn panicking_application_mapper_renders_one_sanitized_fault() {
    const PRIVATE_PANIC: &str = "private mapper panic";

    async fn panic_in_mapping() -> Response {
        defer_failure(|_: &ProblemContext<TestCatalog>| panic!("{PRIVATE_PANIC}"))
    }

    let reports = CountingReports::default();
    let layer = RecourseLayer::builder(catalog())
        .internal::<Internal>()
        .fault_reporter(reports.clone())
        .build()
        .unwrap_or_else(|error| panic!("test layer must build: {error}"));
    let router = Router::new().route("/", get(panic_in_mapping));
    let request = Request::get("/")
        .header("x-request-id", "mapper-panic")
        .body(Body::empty())
        .unwrap_or_else(|error| panic!("test request must build: {error}"));
    let response = layer
        .layer(router)
        .oneshot(request)
        .await
        .unwrap_or_else(|error| match error {});
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(response.headers()["x-request-id"], "mapper-panic");
    let body = to_bytes(response.into_body(), 4096)
        .await
        .unwrap_or_else(|error| panic!("fault body must be readable: {error}"));
    assert!(!String::from_utf8_lossy(&body).contains(PRIVATE_PANIC));
    assert_eq!(reports.count(), 1);
}
