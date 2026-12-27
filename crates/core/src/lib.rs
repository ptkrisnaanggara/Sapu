//! Scanning and cleaning engine for Sapu. Contains no UI code.
//!
//! Scanners only read. The only code that removes user files is [`clean`],
//! and every path it touches must first pass [`safety::check`].

pub mod access;
pub mod apps;
pub mod clean;
pub mod cloud;
pub mod clutter;
pub mod fsutil;
pub mod history;
pub mod homebrew;
pub mod install;
pub mod junk;
pub mod lang;
pub mod lens;
pub mod model;
pub mod monitor;
pub mod offload;
pub mod performance;
pub mod privacy;
pub mod projects;
pub mod protection;
pub mod release;
pub mod rules;
pub mod safety;
pub mod settings;
pub mod trend;
pub mod vitals;

pub use model::*;
