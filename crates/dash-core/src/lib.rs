//! Shared core of the personal dashboard: the data model, the code that reads
//! each data source, and the sample data used until a source is configured.

pub mod charge;
pub mod mail;
pub mod model;
pub mod sample;
pub mod sources;

pub use model::*;
