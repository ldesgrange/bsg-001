//! Executable examples of the bridge, from `crates/bridge/specs/`.
//!
//! Each example runs the bridge in-process against fake Bluetooth, a fake broker and a fake clock.
//! The harness moves the fake clock forward instead of waiting, so an example spanning minutes runs at once.

use std::any::Any;
use std::path::Path;
use std::rc::Rc;

use varar::{Registry, Steps};

#[path = "support/fakes.rs"]
mod fakes;
#[path = "oaths/steps.rs"]
mod steps;

fn build_registry() -> Registry {
    let mut registry = Steps::new();
    steps::steps(&mut registry);
    registry.into_registry()
}

fn context(_oath_file: &str) -> Rc<dyn Any> {
    Rc::new(steps::World::default())
}

fn main() {
    // The bridge's oaths, their configuration and their baselines are in this crate, apart from those of the command line.
    varar_cargotest::run(Path::new(env!("CARGO_MANIFEST_DIR")), build_registry, context);
}
