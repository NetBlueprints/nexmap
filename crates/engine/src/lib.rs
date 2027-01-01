//! Facts about a design: addresses, validation, rules and health.
//!
//! Everything here takes `&Document` and returns plain data, so it can run on
//! another thread from a clone.

pub mod fit;
pub mod graph;
pub mod health;
pub mod iface;
pub mod ip;
pub mod issue;
pub mod kinds;
pub mod length;
pub mod planned;
pub mod port_order;
pub mod port_vlan;
pub mod rules;
pub mod slot;
pub mod topology;
pub mod validate;

#[cfg(test)]
mod testing;

pub use graph::Graph;
pub use health::{HealthReport, PathRedundancy, analyze_health, path_redundancy};
pub use issue::{Code, Issue, Key, Severity};
pub use length::LengthUnit;
pub use validate::validate;
