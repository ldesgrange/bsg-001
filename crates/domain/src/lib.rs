//! Domain concepts for Bluetooth devices.
//!
//! The crate does without the standard library, so it cannot reach the clock, threads, files or the network: only computation and allocation.

#![no_std]

extern crate alloc;

mod device;
pub mod logging;
pub mod minute;
pub mod protocol;
pub mod reading;

pub use device::{DeviceAddress, DeviceInfo, DeviceLabel, DeviceName, DeviceValidationError, Rssi};
