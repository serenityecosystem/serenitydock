//! The contract every data source implements.

use std::fmt;

use sd_core::sensor::SensorSet;

use crate::model::{Source, Values};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderError {
    /// Will not work on this machine (library missing, no such hardware).
    /// The provider is dropped from the chain until the app restarts.
    Unavailable(String),
    /// Failed this time; may work later. Counted by the circuit breaker.
    Transient(String),
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProviderError::Unavailable(why) => write!(f, "unavailable: {why}"),
            ProviderError::Transient(why) => write!(f, "transient: {why}"),
        }
    }
}

pub trait Provider: Send {
    fn source(&self) -> Source;

    /// Indicators this provider may be able to fill. A value it cannot read
    /// at sample time is simply left out of `out`.
    fn covers(&self) -> SensorSet;

    /// Read the indicators in `wanted` that it can, into `out`. Called on the
    /// sensor thread only, never concurrently.
    fn sample(&mut self, wanted: SensorSet, out: &mut Values) -> Result<(), ProviderError>;

    /// Drop OS resources after a period without use. The next `sample` opens
    /// them again.
    fn release(&mut self) {}

    /// The polling interval changed. Providers that drive their own timing
    /// (the hardware helper) pass it on; the rest ignore it.
    fn set_interval(&mut self, _interval: std::time::Duration) {}
}
