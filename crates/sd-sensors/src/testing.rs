//! A configurable fake provider for tests (here and in downstream crates).

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use sd_core::sensor::{SensorId, SensorSet};

use crate::model::{Quality, Source, Values};
use crate::provider::{Provider, ProviderError};

#[derive(Debug, Default)]
pub struct Mock {
    covers: SensorSet,
    values: Vec<(SensorId, f32, Quality)>,
    fail: Option<ProviderError>,
    panic: bool,
    calls: Option<Arc<AtomicU32>>,
    releases: Option<Arc<AtomicU32>>,
}

impl Mock {
    pub fn new(covers: SensorSet) -> Mock {
        Mock {
            covers,
            ..Mock::default()
        }
    }

    pub fn value(mut self, id: SensorId, v: f32) -> Mock {
        self.values.push((id, v, Quality::Measured));
        self
    }

    pub fn estimated(mut self, id: SensorId, v: f32) -> Mock {
        self.values.push((id, v, Quality::Estimated));
        self
    }

    pub fn fail(mut self, e: ProviderError) -> Mock {
        self.fail = Some(e);
        self
    }

    pub fn panics(mut self) -> Mock {
        self.panic = true;
        self
    }

    pub fn counting(mut self, calls: Arc<AtomicU32>) -> Mock {
        self.calls = Some(calls);
        self
    }

    pub fn releases(mut self, releases: Arc<AtomicU32>) -> Mock {
        self.releases = Some(releases);
        self
    }
}

impl Provider for Mock {
    fn source(&self) -> Source {
        Source::Mock
    }

    fn covers(&self) -> SensorSet {
        self.covers
    }

    #[allow(clippy::panic)]
    fn sample(&mut self, wanted: SensorSet, out: &mut Values) -> Result<(), ProviderError> {
        if let Some(c) = &self.calls {
            c.fetch_add(1, Ordering::SeqCst);
        }
        if self.panic {
            panic!("mock provider asked to panic");
        }
        if let Some(e) = &self.fail {
            return Err(e.clone());
        }
        for (id, v, q) in &self.values {
            if wanted.contains(*id) {
                out.set(*id, *v, *q);
            }
        }
        Ok(())
    }

    fn release(&mut self) {
        if let Some(r) = &self.releases {
            r.fetch_add(1, Ordering::SeqCst);
        }
    }
}
