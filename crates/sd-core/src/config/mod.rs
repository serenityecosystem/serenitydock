//! User settings: schema, migrations and the on-disk store.

mod migrate;
mod schema;
mod store;

pub use migrate::Migration;
pub use schema::*;
pub use store::{ConfigError, ConfigStore, LoadReport, write_atomic};
