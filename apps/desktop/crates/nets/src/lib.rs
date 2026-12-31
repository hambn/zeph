//! Runs networks that others trained, from the files they are published as
//! (ONNX), on the processor. Of all that such a file may ask for, it knows what
//! the models in `models.json` need; it says so when one needs more.

mod every;
mod file;
mod mat;
mod net;
mod ops;
mod shape;
mod table;

pub use net::Net;
pub use table::Table;
