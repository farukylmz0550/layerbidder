//! LayerBidder core — everything that must stay independent of GTK.
//!
//! Modules:
//! - [`model`]: plain data types shared across the application.
//! - [`threemf`]: 3MF archive parsing and slicer metadata extraction.
//! - [`formula`]: TOML-based configurable formula system (parse, validate, evaluate).
//! - [`calc`]: cost calculation engine built on top of [`formula`].
//! - [`backup`]: versioned ZIP backup/restore of the database + formulas.

pub mod backup;
pub mod calc;
pub mod error;
pub mod formula;
pub mod model;
pub mod threemf;

pub use error::CoreError;
