//! Tests for replaceable and canonical request-ID generation.

use std::{
    error::Error,
    fmt::{self, Display, Formatter},
    sync::{Arc, Mutex},
};

use axum::body::to_bytes;
use http::StatusCode;
use recourse::{
    fault::PrivateReport,
    http::{CorrelationId, CorrelationIdError, MAX_CORRELATION_ID_BYTES},
    observe::{FaultEvent, FaultReporter},
};
use tower::{Layer, ServiceExt};

use super::{
    RequestIdGenerationError, RequestIdGenerator, UlidRequestIds,
    callback_containment_test::{builder, ok, request},
};

#[test]
fn ulid_generator_returns_distinct_canonical_values() {
    let generator = UlidRequestIds;
    let first = generator.generate().unwrap_or_else(|error| {
        panic!("ULID generator must satisfy the correlation contract: {error}")
    });
    let second = generator.generate().unwrap_or_else(|error| {
        panic!("ULID generator must satisfy the correlation contract: {error}")
    });

    assert_eq!(first.as_str().len(), 26);
    assert!(first.as_str().len() <= MAX_CORRELATION_ID_BYTES);
    assert_ne!(first, second);
    assert!(first.as_str().bytes().all(|byte| byte.is_ascii_graphic()));
}

#[test]
fn applications_can_supply_a_deterministic_generator() {
    struct Deterministic;

    impl RequestIdGenerator for Deterministic {
        fn generate(&self) -> Result<CorrelationId, RequestIdGenerationError> {
            Ok(CorrelationId::new("test-request")?)
        }
    }

    let generated = Deterministic.generate().unwrap_or_else(|error| {
        panic!("test request ID must satisfy the public contract: {error}")
    });
    assert_eq!(generated.as_str(), "test-request");
}

const PROVIDER_CANARY: &str = "PRIVATE_REQUEST_ID_PROVIDER_CANARY";

#[derive(Debug)]
struct ProviderFailure;

impl Display for ProviderFailure {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(PROVIDER_CANARY)
    }
}

impl Error for ProviderFailure {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FailedRequestIds {
    Provider,
    InvalidOutput,
}

impl RequestIdGenerator for FailedRequestIds {
    fn generate(&self) -> Result<CorrelationId, RequestIdGenerationError> {
        match self {
            Self::Provider => Err(RequestIdGenerationError::provider(ProviderFailure)),
            Self::InvalidOutput => CorrelationId::new("").map_err(Into::into),
        }
    }
}

#[derive(Debug, Default, Clone)]
struct RecordingReporter(Arc<Mutex<Vec<(CorrelationId, FailedRequestIds)>>>);

impl FaultReporter for RecordingReporter {
    fn report_fault(&self, event: &FaultEvent, report: &PrivateReport) {
        let failure = report
            .source_error()
            .source()
            .and_then(|error| error.downcast_ref::<RequestIdGenerationError>())
            .unwrap_or_else(|| panic!("report must retain the request ID generation error"));
        let source = failure
            .source()
            .unwrap_or_else(|| panic!("generation error must retain its source"));
        let kind = match failure {
            RequestIdGenerationError::Provider(_) => {
                assert!(source.is::<ProviderFailure>());
                assert!(report.to_string().contains(PROVIDER_CANARY));
                FailedRequestIds::Provider
            }
            RequestIdGenerationError::InvalidOutput(_) => {
                assert_eq!(
                    source.downcast_ref::<CorrelationIdError>(),
                    Some(&CorrelationIdError::Empty)
                );
                FailedRequestIds::InvalidOutput
            }
        };
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push((event.problem_metadata().correlation_id().clone(), kind));
    }
}

#[tokio::test]
async fn generation_failures_report_the_original_source_with_the_fallback_id() {
    for kind in [FailedRequestIds::Provider, FailedRequestIds::InvalidOutput] {
        let reporter = RecordingReporter::default();
        let layer = builder()
            .request_ids(kind)
            .fault_reporter(reporter.clone())
            .build()
            .unwrap_or_else(|error| panic!("test layer must build: {error}"));
        let response = layer
            .layer(tower::service_fn(ok))
            .oneshot(request())
            .await
            .unwrap_or_else(|error| match error {});

        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        let id = response.headers()["x-request-id"]
            .to_str()
            .ok()
            .and_then(|value| CorrelationId::new(value).ok())
            .unwrap_or_else(|| panic!("fallback must echo a valid request ID"));
        let bytes = to_bytes(response.into_body(), 4096)
            .await
            .unwrap_or_else(|error| panic!("fallback body must read: {error}"));
        let problem: serde_json::Value = serde_json::from_slice(&bytes)
            .unwrap_or_else(|error| panic!("fallback body must be JSON: {error}"));
        assert_eq!(
            problem["instance"],
            format!("/problem-occurrences/{}", id.to_uri_path_segment())
        );
        let public_body = problem.to_string();
        assert!(!public_body.contains(PROVIDER_CANARY));
        assert!(!public_body.contains("correlation ID must not be empty"));
        assert_eq!(
            *reporter
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
            [(id, kind)]
        );
    }
}
