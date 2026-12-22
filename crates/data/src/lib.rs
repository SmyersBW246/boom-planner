//! Turns weather files into profiles and answers questions about them.
//! No network access here.
pub mod flight;
pub mod fuel;
pub mod bend;
mod beyond;
pub(crate) mod coast;
pub mod grid;
pub mod igra;
pub mod openmeteo;
pub mod planner;
pub mod session;
