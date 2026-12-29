//! Re-exports the reusable `hoodtuber-engine` crate plus app-only offline CLI and GPU tests.
pub use hoodtuber_engine::{animation, gpu, image, package, renderer};

#[cfg(test)]
mod gpu_test;
pub mod offline;
