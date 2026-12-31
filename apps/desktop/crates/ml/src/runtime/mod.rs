//! Runs ONNX neural networks on the CPU without external dependencies.

mod every;
mod file;
mod mat;
mod net;
mod ops;
mod shape;
mod table;

pub use net::Net;
pub use table::Table;
