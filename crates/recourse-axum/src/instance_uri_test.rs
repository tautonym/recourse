//! Fallback correlation coverage for invalid or panicking instance factories.

use std::sync::{Arc, Mutex};

use axum::body::to_bytes;
use http::StatusCode;
use recourse::http::CorrelationId;
use tower::{Layer, ServiceExt};

use super::callback_containment_test::{CANARY, RecordingReporter, builder, ok, request};
use crate::{RequestIdGenerationError, RequestIdGenerator};

#[derive(Debug)]
struct FixedRequestId;

impl RequestIdGenerator for FixedRequestId {
    fn generate(&self) -> Result<CorrelationId, RequestIdGenerationError> {
        Ok(CorrelationId::new("generated/request")?)
    }
}

#[tokio::test]
async fn instance_uri_failures_preserve_resolved_correlation() {
    for (incoming, expected_id, expected_segment) in [
        (
            Some("trusted?request"),
            "trusted?request",
            "trusted%3Frequest",
        ),
        (None, "generated/request", "generated%2Frequest"),
    ] {
        for panics in [false, true] {
            let reports = Arc::new(Mutex::new(Vec::new()));
            let layer = builder()
                .request_ids(FixedRequestId)
                .instance_uri(move |_| {
                    assert!(!panics, "{CANARY}");
                    format!("/invalid {CANARY}")
                })
                .fault_reporter(RecordingReporter(Arc::clone(&reports)))
                .build()
                .unwrap_or_else(|error| panic!("test layer must build: {error}"));
            let mut request = request();
            if let Some(id) = incoming {
                request
                    .headers_mut()
                    .insert("x-request-id", http::HeaderValue::from_static(id));
            }
            let response = layer
                .layer(tower::service_fn(ok))
                .oneshot(request)
                .await
                .unwrap_or_else(|error| match error {});

            assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
            assert_eq!(response.headers()["x-request-id"], expected_id);
            let bytes = to_bytes(response.into_body(), 4096)
                .await
                .unwrap_or_else(|error| panic!("fallback body must read: {error}"));
            let problem: serde_json::Value = serde_json::from_slice(&bytes)
                .unwrap_or_else(|error| panic!("fallback body must be JSON: {error}"));
            assert_eq!(
                problem["instance"],
                format!("/problem-occurrences/{expected_segment}")
            );
            assert!(!problem.to_string().contains(CANARY));
            let reports = reports
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            assert_eq!(reports.len(), 1);
            let (reported_id, report) = &reports[0];
            assert_eq!(reported_id.as_str(), expected_id);
            assert!(report.contains("request_scope_preparation"));
            if panics {
                assert!(report.contains(CANARY));
            }
        }
    }
}
