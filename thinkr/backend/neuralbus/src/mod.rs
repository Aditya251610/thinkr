//! neuralbus/src/mod.rs
//!
//! Root module for the NeuralBus crate.

pub mod bus;
pub mod handler;
pub mod message;

pub use bus::{NeuralBus, BusMessage, BusConfig};
pub use handler::register_default_handlers;
pub use message::{MessageEnvelope, MessageKind};
pub use crate::lib::BusController;
