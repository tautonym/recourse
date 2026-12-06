//! Per-request correlation, occurrence, and bounded route preparation.

use std::{
    error::Error,
    fmt::{self, Display, Formatter},
    panic::{AssertUnwindSafe, catch_unwind},
};

use axum::{body::Body, extract::MatchedPath};
use http::Request;
use recourse::{
    http::{CorrelationId, ProblemOccurrence, ProblemOccurrenceError},
    observe::{HttpEventContext, NormalizedRoute},
};

use crate::{
    ProblemContext,
    layer::LayerConfig,
    panic::RecoveredPanic,
    request_id::{RequestIdGenerationError, RequestIdGenerator, UlidRequestIds},
};

pub(crate) fn prepare<C: recourse::catalog::CatalogSpec>(
    request: &Request<Body>,
    config: &LayerConfig<C>,
) -> Result<(ProblemContext<C>, CorrelationId), PreparationFailure> {
    let correlation_id = contain_preparation(|| {
        incoming_id(request, config)
            .map_or_else(|| config.request_ids.generate(), Ok)
            .map_err(ScopeError::RequestId)
    })
    .map_err(|error| PreparationFailure {
        correlation_id: None,
        error,
    })?;
    let context = contain_preparation(|| {
        let instance = (config.instance_uri)(&correlation_id);
        let occurrence = ProblemOccurrence::new(correlation_id.clone(), instance)
            .map_err(ScopeError::ProblemOccurrence)?;
        Ok(ProblemContext::new(
            config.runtime.clone(),
            occurrence,
            event_context(request),
        ))
    });
    match context {
        Ok(context) => Ok((context, correlation_id)),
        Err(error) => Err(PreparationFailure {
            correlation_id: Some(correlation_id),
            error,
        }),
    }
}

fn contain_preparation<T>(
    prepare: impl FnOnce() -> Result<T, ScopeError>,
) -> Result<T, ScopeError> {
    catch_unwind(AssertUnwindSafe(prepare)).unwrap_or_else(|payload| {
        Err(ScopeError::Panic(RecoveredPanic::from_payload(
            payload.as_ref(),
        )))
    })
}

pub(crate) fn event_context(request: &Request<Body>) -> HttpEventContext {
    let context = HttpEventContext::new().with_method(request.method().clone());
    request
        .extensions()
        .get::<MatchedPath>()
        .and_then(|path| NormalizedRoute::new(path.as_str()).ok())
        .map_or(context.clone(), |route| context.with_route(route))
}

pub(crate) fn fallback_occurrence(
    correlation_id: Option<CorrelationId>,
) -> Option<ProblemOccurrence> {
    let correlation_id = correlation_id.or_else(|| UlidRequestIds.generate().ok())?;
    let instance = default_instance_uri(&correlation_id);
    ProblemOccurrence::new(correlation_id, instance).ok()
}

pub(crate) fn default_instance_uri(correlation_id: &CorrelationId) -> String {
    format!(
        "/problem-occurrences/{}",
        correlation_id.to_uri_path_segment()
    )
}

fn incoming_id<C: recourse::catalog::CatalogSpec>(
    request: &Request<Body>,
    config: &LayerConfig<C>,
) -> Option<CorrelationId> {
    request
        .headers()
        .get(&config.request_id_header)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| CorrelationId::new(value).ok())
}

/// Request-scoping failure with the ID resolved before it, if any.
#[derive(Debug)]
pub(crate) struct PreparationFailure {
    pub(crate) correlation_id: Option<CorrelationId>,
    pub(crate) error: ScopeError,
}

#[derive(Debug)]
pub(crate) enum ScopeError {
    RequestId(RequestIdGenerationError),
    ProblemOccurrence(ProblemOccurrenceError),
    Panic(RecoveredPanic),
}

impl Display for ScopeError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::RequestId(error) => write!(formatter, "generate request ID: {error}"),
            Self::ProblemOccurrence(error) => {
                write!(formatter, "generate Problem instance: {error}")
            }
            Self::Panic(panic) => Display::fmt(panic, formatter),
        }
    }
}

impl Error for ScopeError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::RequestId(error) => Some(error),
            Self::ProblemOccurrence(error) => Some(error),
            Self::Panic(_) => None,
        }
    }
}
