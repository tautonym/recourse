# recourse-axum

`recourse-axum` is the Axum/Tower adapter for Recourse's framework-neutral,
versioned failure contracts.

```toml
[dependencies]
axum = "0.8"
recourse = "=0.0.1-rc.4"
recourse-axum = "=0.0.1-rc.4"
```

The layer owns request correlation, request-scoped `ProblemContext`, panic and
service-error fallback, response translation, and observation timing. Catalog
identity, status selection, required headers, JSON encoding, compatibility, and
private/public separation remain in `recourse`.

The panic boundary covers request scoping, Tower readiness and synchronous
`call`, and the returned service future while the response can still be
replaced. Observer and reporter panics are isolated per invocation so telemetry
cannot suppress a caller response. These callbacks still execute synchronously:
keep them fast, nonblocking, nonpanicking, and internally bounded, preferably by
using a nonblocking send into an application-owned bounded channel.

Applications build the layer from an explicit catalog, an explicitly registered
internal diagnostic, and an explicit fault-reporting choice: either a
`FaultReporter` or the deliberate `discard_faults()` opt-out. Handlers can
use `HandlerResult<T>` and construct expected Problems or private faults
through the request-scoped context.

Given application-owned `ServiceCatalog`, `ResourceMissing`, and
`InternalError` declarations, the complete Axum boundary is:

```rust
use axum::{Router, routing::get};
use recourse::{
    catalog::Catalog,
    diagnostic::NoEvidence,
};
use recourse_axum::{HandlerResult, ProblemContext, RecourseLayer};

async fn missing(
    problems: ProblemContext<ServiceCatalog>,
) -> HandlerResult<&'static str> {
    Err(problems.problem::<ResourceMissing>(NoEvidence))
}

fn router() -> Result<Router, Box<dyn std::error::Error>> {
    let catalog = Catalog::<ServiceCatalog>::builder()
        .problem::<ResourceMissing>()
        .problem::<InternalError>()
        .build()?;
    let layer = RecourseLayer::builder(catalog)
        .internal::<InternalError>()
        .discard_faults()
        .build()?;

    Ok(Router::new()
        .route("/resources/{id}", get(missing))
        .layer(layer))
}
```

## Application errors

A handler can also return `Result<T, ApiError>` and use `?` on services that
return `ApiError` or an error it implements `From` for. Put the HTTP mapping
in the error's `IntoResponse` implementation. The same `RecourseLayer` renders
it with the request's correlation and reporting context.

```rust
use axum::response::{IntoResponse, Response};
use recourse::{diagnostic::NoEvidence, fault::PrivateReport};
use recourse_axum::{ProblemContext, defer_failure};

enum ApiError {
    Missing,
    Storage(std::io::Error),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        defer_failure(move |problems: &ProblemContext<ServiceCatalog>| match self {
            Self::Missing => problems.problem::<ResourceMissing>(NoEvidence),
            Self::Storage(error) => problems.internal_fault(PrivateReport::new(error)),
        })
    }
}
```

Place middleware that reads the completed status or body outside the Recourse
layer. See the Dispatch reference API's job lookup handler for a working example.

## Private reporting and request IDs

`discard_faults()` is an explicit opt-out for applications that already record
private failures elsewhere. Otherwise provide an application-owned
`FaultReporter`; layer construction fails closed if neither choice is made.

Custom `RequestIdGenerator` implementations return `RequestIdGenerationError`.
Use `.map_err(RequestIdGenerationError::provider)?` for an error from the ID
provider. Use `?` on `CorrelationId::new` to report invalid output. Both
variants retain their source for private reporting.

Recourse core produces the canonical status, headers, and JSON bytes.
`recourse-axum` owns request context and lifecycle translation, then places
those bytes into an Axum response without redefining the protocol.

See the [repository](https://github.com/zsumz/recourse) for the Dispatch Axum
reference API and executable lifecycle tests.
