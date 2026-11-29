//! Executable examples from `specs/`.
//!
//! The examples run against fake Bluetooth devices by default.
//! With `BSG001_E2E_REAL=1` they run against a real BSG-001 nearby, using the real Bluetooth adapters.
//! An example that only a fake can reproduce is then reported as ignored, with the reason.
//! An example that renames the device puts the original name back afterwards.

use std::any::Any;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use libtest_mimic::{Arguments, Completion, Failed, Trial};
use varar::{Registry, Steps};
use varar_core::reference::{OathWorkspace, build_workspace};
use varar_runner::{example_names, find_oaths, plan_oath};

#[path = "oaths/decisions.rs"]
mod decisions;
#[path = "support/fakes.rs"]
mod fakes;
#[path = "oaths/protocol.rs"]
mod protocol;
#[path = "support/report.rs"]
mod report;
#[path = "oaths/sessions.rs"]
mod sessions;
#[path = "oaths/world.rs"]
mod world;

use world::{E2E_STEPS, SKIPPED, World, hardware};

fn build_registry() -> Registry {
    let mut steps = Steps::new();
    sessions::steps(&mut steps);
    decisions::steps(&mut steps);
    protocol::steps(&mut steps);
    steps.into_registry()
}

fn context(_oath_file: &str) -> Rc<dyn Any> {
    Rc::new(World::default())
}

/// Every oath, by its path from the repository root, with its source, and the workspace that resolves the references between them.
fn load_oaths(root: &Path) -> (Vec<(String, String)>, OathWorkspace) {
    let config = varar_config::read_config(root).unwrap_or_else(|error| panic!("{error}"));
    let oaths: Vec<(String, String)> = find_oaths(&config, root)
        .iter()
        .map(|path| {
            let relative = path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/");
            (relative, std::fs::read_to_string(path).expect("the oath can be read"))
        })
        .collect();
    let documents: Vec<_> = oaths.iter().map(|(path, source)| varar_core::parse::parse(path, source)).collect();
    let workspace = build_workspace(&documents);
    (oaths, workspace)
}

/// Render the oaths, with the results of the last run, as a site in `out`.
fn specs_report(root: &Path, out: &Path) {
    let (oaths, workspace) = load_oaths(root);
    let registry = build_registry();
    let e2e = E2E_STEPS.take();
    report::render_site(root, out, &oaths, &registry, &workspace, |step| e2e.contains(&step.expression))
        .unwrap_or_else(|error| panic!("the report could not be written to {}: {error}", out.display()));
    println!("The report is in {}", out.join("index.html").display());
}

/// One trial per example, like `varar_cargotest`, except that an example can skip itself while it runs.
///
/// Drift is left alone: the run against the fakes reconciles `varar.lock.json`.
fn hardware_trials(root: &Path) -> Vec<Trial> {
    let (oaths, workspace) = load_oaths(root);
    let workspace = Arc::new(workspace);
    let registry = build_registry();
    let mut trials = Vec::new();
    for (path, source) in oaths {
        let names = example_names(&plan_oath(&path, &source, &registry, &workspace));
        for (index, name) in names.into_iter().enumerate() {
            let (path, source, workspace) = (path.clone(), source.clone(), Arc::clone(&workspace));
            trials.push(Trial::ignorable_test(format!("{path}::{name}"), move || {
                SKIPPED.set(None);
                let outcome = varar_cargotest::run_one(&path, &source, &path, build_registry, context, index, &workspace);
                match (SKIPPED.take(), outcome) {
                    (Some(reason), _) => Ok(Completion::ignored_with(reason)),
                    (None, Ok(())) => Ok(Completion::Completed),
                    (None, Err(failure)) => Err(Failed::from(failure)),
                }
            }));
        }
    }
    trials
}

fn main() {
    // The oaths, their configuration and their baselines are at the root of the repository, two levels above this crate.
    let repository_root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(2).expect("the crate is in crates/ of the repository");
    if let Some(out) = std::env::var_os("BSG001_SPECS_REPORT") {
        // A relative path is from the repository root, not from this crate, where cargo runs the tests.
        return specs_report(repository_root, &repository_root.join(out));
    }
    if hardware() {
        libtest_mimic::run(&Arguments::from_args(), hardware_trials(repository_root)).exit();
    }
    varar_cargotest::run(repository_root, build_registry, context);
}
