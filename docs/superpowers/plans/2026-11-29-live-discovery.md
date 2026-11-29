# Live Discovery Implementation Plan

> **For agentic workers:** Use the executing-plans skill to implement this plan.

**Goal:** Print each discovered BSG-001 as soon as it is found so that the user can stop scanning with Ctrl-C.

**Architecture:** Deliver sightings incrementally through the scanner port and application filtering to the CLI, which writes and flushes each device line immediately.
Preserve the existing scan behavior for device connections and the existing discovery filtering and output format.

**Tech Stack:** Rust, Tokio, btleplug, Varar.

**Spec:** Approved design in the conversation; executable behavior belongs in `specs/discovery.md`.

## Global Constraints

- Follow `AGENTS.md`: write the oath and its bindings before production code, run Varar and inspect its failures, then implement in small tested steps.
- Preserve the `adapters -> application -> domain` dependency direction and `no_std` application.
- Keep existing discovery timeout, no-device notice, address validation, live-sighting rules, and output escaping.
- Do not require Bluetooth hardware for tests.
- Review and commit `varar.lock.json` changes only when intentional.

## Review Focus

- A remembered device must not be reported until a live advertisement arrives.
- Repeated advertisements must not produce duplicate lines.
- An unrelated device must neither be printed nor suppress the no-device notice.
- Output must be flushed before the scan completes, including when redirected to a pipe.
- A scan error after a device was printed must be reported without retracting or duplicating that output.

### Task 1: Specify and implement incremental discovery

**Files:**
- Modify: `specs/discovery.md`, `crates/cli/tests/oaths/sessions.rs`, `crates/cli/tests/oaths/world.rs`, `varar.lock.json`.
- Modify: `crates/application/src/ports.rs`, `crates/application/src/discover.rs`.
- Modify: `crates/cli/src/adapters/bluetooth.rs`, `crates/cli/src/adapters/cli.rs`, `crates/cli/src/main.rs`.
- Modify: `crates/cli/tests/support/fakes.rs` and affected tests, including `crates/cli/tests/application_discover.rs` and `crates/cli/tests/cli.rs`.

**Interfaces:**
- Extend the scanner port and discovery use case with an incremental callback carrying `DeviceInfo`; retain collection where needed by existing hardware helpers.
- Inject the CLI output writer so tests can observe writes before the scanner completes and the executable can flush standard output directly.

- [ ] Add an executable oath showing a matching device appearing before the timeout, with subsequent advertisements not repeating it; mark the timing-controlled example fake-only for hardware.
- [ ] Add matching world and step bindings, with a controlled fake scanner that checks output while its scan remains in progress.
- [ ] Run `mise run specs-e2e`, read the expected failure, and review the resulting oath lock changes.
- [ ] Add focused failing tests for application filtering, incremental flushed CLI output, repeated reports, no match, and an error following a printed device.
- [ ] Adapt the scanner port and application to deliver filtered sightings incrementally; preserve existing collection callers where needed.
- [ ] Update Bluetooth scanning to read and report eligible properties during the scan without changing the early-stop path used for connections.
- [ ] Update the CLI and executable to write and flush each matching line as it arrives, and emit the no-device notice only after a successful empty scan.
- [ ] Run `mise run specs-e2e` after each production step and resolve failures without weakening the oath.
- [ ] Run the relevant focused tests and `mise run check`; review the diff against the engineering principles in `AGENTS.md`.
