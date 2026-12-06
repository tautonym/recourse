//! Axum lifecycle translation around framework-neutral Recourse values.

#![deny(missing_docs)]

mod application;
mod builder;
mod context;
mod failure;
mod layer;
mod observation;
mod panic;
mod request_id;
mod runtime;
mod scope;

pub use application::defer_failure;
pub use builder::{LayerBuildError, RecourseLayerBuilder};
pub use context::{MissingProblemContext, ProblemContext};
pub use failure::{HandlerResult, HttpFailure};
pub use layer::{RecourseLayer, RecourseService};
pub use request_id::{RequestIdGenerationError, RequestIdGenerator, UlidRequestIds};

#[cfg(test)]
mod application_test;
#[cfg(test)]
mod builder_test;
#[cfg(test)]
mod callback_containment_test;
#[cfg(test)]
mod containment_test;
#[cfg(test)]
mod failure_test;
#[cfg(test)]
mod fallback_test;
#[cfg(test)]
mod fault_test;
#[cfg(test)]
mod instance_uri_test;
#[cfg(test)]
mod layer_test;
#[cfg(test)]
mod request_id_test;
#[cfg(test)]
mod service_error_test;
