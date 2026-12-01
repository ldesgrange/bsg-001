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
#[path = "../../../tests/support/report.rs"]
mod report;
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

/// Render the bridge's oaths, with the results of the last run, as a site in `out`.
///
/// Every example runs the bridge itself, so every step counts as e2e.
fn specs_report(root: &Path, out: &Path) {
    let (oaths, workspace) = report::load_oaths(root);
    report::render_site(root, out, &oaths, &build_registry(), &workspace, |_| true).unwrap_or_else(|error| panic!("the report could not be written to {}: {error}", out.display()));
    println!("The report is in {}", out.join("index.html").display());
}

fn main() {
    // The bridge's oaths, their configuration and their baselines are in this crate, apart from those of the command line.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    if let Some(out) = std::env::var_os("BSG001_SPECS_REPORT") {
        // A relative path is from the repository root, two levels above this crate, as for the command line's report.
        let repository_root = root.ancestors().nth(2).expect("the crate is in crates/ of the repository");
        return specs_report(root, &repository_root.join(out));
    }
    varar_cargotest::run(root, build_registry, context);
}
