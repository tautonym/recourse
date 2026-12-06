//! Maps application errors at the Recourse response boundary.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex, PoisonError},
};

use axum::{
    body::{Body, HttpBody},
    response::{IntoResponse, Response},
};
use http::{
    HeaderValue, StatusCode,
    header::{CONTENT_ENCODING, CONTENT_LENGTH, CONTENT_TYPE, TRANSFER_ENCODING},
};
use recourse::catalog::CatalogSpec;

use crate::{HttpFailure, ProblemContext, panic::RecoveredPanic, runtime::private_report};

type FailureMapper<C> = dyn FnOnce(&ProblemContext<C>) -> HttpFailure + Send;
type SharedMapper<C> = Arc<Mutex<Option<Box<FailureMapper<C>>>>>;

struct DeferredFailure<C: CatalogSpec>(SharedMapper<C>);

impl<C: CatalogSpec> Clone for DeferredFailure<C> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

/// Defers an application error's conversion to a catalog-governed response.
///
/// Call this in the application's [`IntoResponse`] implementation. The
/// [`RecourseLayer<C>`](crate::RecourseLayer) invokes the mapper with the same
/// request context used for correlation and observation. The mapper runs at
/// most once. Without a matching layer, the response is an empty 500.
///
/// Place middleware that reads the final status or body outside the Recourse
/// layer so it sees the rendered response.
pub fn defer_failure<C: CatalogSpec>(
    map: impl FnOnce(&ProblemContext<C>) -> HttpFailure + Send + 'static,
) -> Response {
    let mut response = StatusCode::INTERNAL_SERVER_ERROR.into_response();
    let mapper: Box<FailureMapper<C>> = Box::new(map);
    response
        .extensions_mut()
        .insert(DeferredFailure(Arc::new(Mutex::new(Some(mapper)))));
    response
}

pub(crate) fn render<C: CatalogSpec>(
    response: &mut Response,
    context: &ProblemContext<C>,
    head: bool,
) {
    let Some(deferred) = response.extensions_mut().remove::<DeferredFailure<C>>() else {
        return;
    };
    let map = deferred
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let Some(map) = map else {
        return;
    };

    let rendered =
        catch_unwind(AssertUnwindSafe(|| map(context).into_response())).unwrap_or_else(|payload| {
            let panic = RecoveredPanic::from_payload(payload.as_ref());
            context
                .internal_fault(private_report(panic, "application_error_mapping"))
                .into_response()
        });
    let (parts, body) = rendered.into_parts();
    *response.status_mut() = parts.status;
    let headers = response.headers_mut();
    for name in [
        CONTENT_LENGTH,
        CONTENT_TYPE,
        CONTENT_ENCODING,
        TRANSFER_ENCODING,
    ] {
        headers.remove(name);
    }
    headers.extend(parts.headers);
    if let Some(length) = body.size_hint().exact() {
        headers.insert(CONTENT_LENGTH, HeaderValue::from(length));
    }
    *response.body_mut() = if head { Body::empty() } else { body };
}
