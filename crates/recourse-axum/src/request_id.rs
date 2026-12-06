//! Replaceable generation of validated request-correlation identities.

use std::{
    error::Error,
    fmt::{self, Display, Formatter},
};

use recourse::http::{CorrelationId, CorrelationIdError};

/// Generates request IDs that satisfy Recourse's echo-safe profile.
pub trait RequestIdGenerator: Send + Sync + 'static {
    /// Generates one visible-ASCII, bounded correlation ID.
    ///
    /// Use [`RequestIdGenerationError::provider`] for a failure to produce a value.
    /// Validation errors from [`CorrelationId::new`] convert with `?`.
    fn generate(&self) -> Result<CorrelationId, RequestIdGenerationError>;
}

/// Failure to produce or validate a generated request ID.
///
/// Recourse keeps this error and its source in private fault reporting.
#[derive(Debug)]
#[non_exhaustive]
pub enum RequestIdGenerationError {
    /// The provider failed before returning a value.
    Provider(Box<dyn Error + Send + Sync>),
    /// The provider's output failed correlation ID validation.
    InvalidOutput(CorrelationIdError),
}

impl RequestIdGenerationError {
    /// Preserves the original provider failure as a private error source.
    pub fn provider(source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self::Provider(source.into())
    }
}

impl From<CorrelationIdError> for RequestIdGenerationError {
    fn from(error: CorrelationIdError) -> Self {
        Self::InvalidOutput(error)
    }
}

impl Display for RequestIdGenerationError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Provider(error) => write!(formatter, "request ID provider failed: {error}"),
            Self::InvalidOutput(error) => {
                write!(formatter, "invalid generated request ID: {error}")
            }
        }
    }
}

impl Error for RequestIdGenerationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Provider(error) => Some(error.as_ref()),
            Self::InvalidOutput(error) => Some(error),
        }
    }
}

/// ULID request-ID generator.
#[derive(Debug, Clone, Copy, Default)]
pub struct UlidRequestIds;

impl RequestIdGenerator for UlidRequestIds {
    fn generate(&self) -> Result<CorrelationId, RequestIdGenerationError> {
        Ok(CorrelationId::new(ulid::Ulid::new().to_string())?)
    }
}
