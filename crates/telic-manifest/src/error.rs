//! Error types for `telic-manifest`.

use std::fmt::{Display, Formatter};

/// Errors produced while parsing, compiling, or applying a Telic manifest.
#[derive(Debug)]
pub enum ManifestError {
    /// Strict YAML/JSON syntax or forbidden-construct error.
    Parse(String),
    /// Manifest or package semantic validation error.
    Validation(String),
    /// Package import resolution error.
    Import(String),
    /// I/O error reading manifest, package, or store files.
    Io(std::io::Error),
    /// Core kernel validation or sealing error.
    Core(telic_core::CoreError),
    /// Runtime composition or execution error.
    Runtime(telic_runtime::RuntimeError),
    /// Composition error during binding admission.
    Composition(telic_runtime::CompositionError),
    /// Durable coordinator or store error.
    Durable(telic_durable::DurableError),
}

impl Display for ManifestError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Parse(msg) => write!(f, "manifest parse error: {msg}"),
            Self::Validation(msg) => write!(f, "manifest validation error: {msg}"),
            Self::Import(msg) => write!(f, "manifest import error: {msg}"),
            Self::Io(err) => write!(f, "manifest I/O error: {err}"),
            Self::Core(err) => write!(f, "core kernel error: {err}"),
            Self::Runtime(err) => write!(f, "runtime error: {err}"),
            Self::Composition(err) => write!(f, "composition error: {err}"),
            Self::Durable(err) => write!(f, "durable runtime error: {err}"),
        }
    }
}

impl std::error::Error for ManifestError {}

impl From<std::io::Error> for ManifestError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<telic_core::CoreError> for ManifestError {
    fn from(value: telic_core::CoreError) -> Self {
        Self::Core(value)
    }
}

impl From<telic_runtime::RuntimeError> for ManifestError {
    fn from(value: telic_runtime::RuntimeError) -> Self {
        Self::Runtime(value)
    }
}

impl From<telic_runtime::CompositionError> for ManifestError {
    fn from(value: telic_runtime::CompositionError) -> Self {
        Self::Composition(value)
    }
}

impl From<telic_durable::DurableError> for ManifestError {
    fn from(value: telic_durable::DurableError) -> Self {
        Self::Durable(value)
    }
}

/// Convenient result alias for `telic-manifest`.
pub type ManifestResult<T> = Result<T, ManifestError>;
