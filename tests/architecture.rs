//! The layers are crates, so the compiler keeps each one to the dependencies its manifest declares.
//! This test keeps the manifests themselves from letting infrastructure into the inner layers.

use std::process::Command;

use serde_json::Value;

/// The packages each workspace package depends on, normal, development and build dependencies alike.
fn dependencies(package: &str) -> Vec<String> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--no-deps", "--offline"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let metadata: Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages = metadata["packages"].as_array().unwrap();
    let found = packages
        .iter()
        .find(|candidate| candidate["name"] == package)
        .unwrap_or_else(|| panic!("no package {package}"));
    found["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|dependency| dependency["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn the_domain_depends_on_nothing() {
    assert_eq!(dependencies("bsg-001-domain"), Vec::<String>::new());
}

#[test]
fn the_application_depends_on_the_domain_only() {
    assert_eq!(dependencies("bsg-001-application"), ["bsg-001-domain"]);
}
