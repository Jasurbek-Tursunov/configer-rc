#![doc = include_str!("../README.md")]

mod config;
mod duration;
mod error;
mod loader;
mod mask;
mod rules;

pub use config::Config;
pub use error::{ConfigError, FieldError};
