# BSG-001 agent guide

## Markdown

- Put each complete sentence on its own line in Markdown files.
- Do not hard-wrap a sentence before it is complete.
- Keep sentences concise enough to remain one readable line.

## How we work

We use Varar for behaviour-driven development.
When you implement a feature or fix a bug, you must:

1. Write or update a `*.md` oath before touching production code. 
   The oath describes the behaviour in plain English with concrete examples.
2. Write or update the matching step definitions in `crates/cli/tests/oaths/`, or in `crates/bridge/tests/oaths/` for the bridge.
   Varar gives each file of step definitions its own world, so a step that reads or changes the world belongs in `crates/cli/tests/oaths/sessions.rs`, or in `crates/bridge/tests/oaths/steps.rs` for the bridge.
3. Run the Varar suite and read the failures.
4. Implement the production code in small steps, running the suite after each step.
5. When the suite is green and you believe the feature is complete, review your diff against the engineering principles below, especially what `mise run check` cannot enforce: logic in adapters that belongs in the application, primitives standing in for domain concepts, duplicated knowledge, code built for needs nobody has.
   Fix what your change introduced, then stop and summarise what you changed, naming any deviation you kept and why.
   Do not refactor unrelated code.

When several examples share a world state, write it once under its own heading and link to it — but keep the chain shallow: one level, two at the outside.
If setup repeats because it is one idea spelled out in several sentences, write the missing step instead of sharing the sentences.

The oath is the contract.
If you cannot satisfy the oath, surface the disagreement instead of changing the oath to match your implementation.

## Workflow

- The tool is written in Rust, as a Cargo workspace: one crate per layer.
  The domain is in `crates/domain`, the application in `crates/application`, the Bluetooth adapters in `crates/bluetooth`, the command line in `crates/cli`, and the MQTT bridge in `crates/bridge`.
  The command line and the bridge are the two clients; the repository is mainly for the command line, and the bridge is an add-on kept here for simplicity.
  The root `Cargo.toml` only holds the workspace settings.
  `mise.toml` provisions the Rust toolchain.
- Use `mise run <task>` for repository operations.
  Run `mise install` after cloning; it also downloads the crates and registers the pre-commit and pre-push hooks.
  Run the applicable quality tasks before completing a change.
- Run focused tests with `cargo test --locked --test cli` (replace the test name as needed).
- Keep `Cargo.lock` synchronized through `cargo`, and build with `--locked`.
- Treat `specs/` as the source of truth for both documentation and executable behavior.
  Run `mise run specs-e2e` after changing an oath of the command line or its bindings, and `mise run bridge-specs-e2e` after changing an oath of the bridge or its bindings.
  Keep inferred and hypothetical protocol findings as prose until they can be verified by an executable oath.
  Varar oaths run against fake Bluetooth devices by default.
  `mise run specs-e2e` runs every oath of the command line against the fakes, and `mise run bridge-specs-e2e` every oath of the bridge; neither needs hardware, so both run in CI.
  CI runs the tasks of `mise run check` one by one, then `mise run audit` and `mise run secrets`, on every push, whatever the branch.
  `mise run coverage` reports which code the tests and the oaths run; on `main`, CI publishes the report with the manual, and no minimum is enforced.
  Pushing a `v*` tag that matches `version` in the root `Cargo.toml` publishes a GitHub release of the Linux x86_64 binary and pushes the bridge's Linux x86_64 image to `ghcr.io/ldesgrange/bsg-001-bridge`, tagged with the version and `latest` (`.github/workflows/release.yml`); `mise run build` builds the same binary locally.
  `mise run specs-e2e-real` is an explicit hardware opt-in: it runs the oaths a real BSG-001 nearby can reproduce, using the real Bluetooth adapters.
  Bindings must skip the examples a real device cannot reproduce, and an example that changes a real device must put its state back afterwards.
- The bridge has oaths of its own, apart from the command line's, so neither suite runs the other's examples.
  They are in `crates/bridge/specs/`, with their bindings in `crates/bridge/tests/oaths/`, their fakes in `crates/bridge/tests/support/fakes.rs`, and their own `varar.config.json` and `varar.lock.json` in `crates/bridge/`.
  Varar reads the configuration and the lock file from the directory its runner is given, so the root files cover only the command line's oaths in `specs/`.
  The bridge's oaths are end-to-end only: each example runs the bridge in-process against fake Bluetooth, a fake broker and a fake clock, and describes only what the bridge does to the device and what reaches the broker, never protocol frames.
  The harness moves the fake clock from one wait to the next instead of waiting, so an example spanning minutes runs at once.
  `mise run bridge-specs-e2e` runs them, needs no hardware, and is part of `mise run check` and CI.
  The bridge has no hardware opt-in task yet: one is added once a bridge example can run against a real device.
  `mise run bridge-image` builds the bridge's container image from `crates/bridge/Containerfile`, whose base images are pinned by digest under the same three-day cooldown; the release workflow builds the same image and publishes it.

## Supply chain

- Do not override the three-day release cooldown of mise or Cargo, or install/update dependencies published within the previous three days unless the user explicitly authorizes it.
  The cooldown guards against a release pushed from a hijacked maintainer account, not against keeping a known bad version.
  When a locked version is vulnerable or yanked and every fixed version is still within the cooldown, update that one dependency anyway, as a temporary exception.
  Read the release notes and the source diff first, since a rushed fix is also what an attacker would publish, and say in the commit why the exception was needed.
  Override the cooldown for that single command only, such as `CARGO_REGISTRY_GLOBAL_MIN_PUBLISH_AGE="0 days" cargo update -p <crate> --precise <version>`, never in a configuration file.
- Keep `mise.lock` and `Cargo.lock` committed and current when their respective tools or dependencies change.
  If adding a third-party pre-commit plugin, pin it to an immutable revision.
- Pin every GitHub Action in `.github/workflows/` to a commit, with its release as a comment, and apply the same three-day cooldown to new releases.
- Dependabot proposes updates of the crates and of the GitHub Actions, with the same cooldown.
  It cannot read `mise.toml`, so the tools pinned there are updated by hand.
- Commit `varar.lock.json` with intentional oath changes.
  Never accept drift with `VARAR_UPDATE=1` without reviewing the behavioral change.

## Architecture and testing

- Preserve the enforced dependency direction: `adapters -> application -> domain`.
  The crates' manifests enforce it: the domain crate has no dependencies and the application crate depends on the domain only.
  Do not add a dependency to either crate; `mise run architecture` checks them against the allow list in each crate's `deny.toml`, and fails if you do.
  Both crates are `#![no_std]`, so they cannot use infrastructure through the standard library either, such as the system clock, threads, files or the network: use `core` and `alloc`, and do not add `extern crate std`.
- The command line and the bridge never depend on each other: what both need goes in the application, the domain or `crates/bluetooth`.
  Each client's `deny.toml` bans the other client, and `mise run architecture` fails if either depends on it.
- Keep Bluetooth access behind application ports.
  The device port carries the device's frames: the protocol is domain knowledge (`crates/domain/src/protocol.rs`), so the Bluetooth adapter only moves bytes and the oaths check the frames against the fakes.
  Unit tests must use fakes/mocks and must not require Bluetooth hardware; mark hardware tests `#[ignore]` so they run only on explicit opt-in.
- Keep time behind application ports too: `Clock` reads the date and time, and `Timer` waits, so scheduling can run on fake time.
- The bridge publishes through its `Publisher` port: the bridge decides the topics and payloads, and the MQTT adapter only sends them.
- The device is dedicated to the bridge: on startup the bridge puts it into measuring without recording whatever its state, which erases the records it holds, and does not guard against it (`crates/bridge/specs/startup.md`).
  The bridge logs through its `Log` port, a failure once and not on every retry.
- Identify BSG-001 devices from an advertised name beginning with `BLE_Gamma`.
  Each device has a random address that never changes, so the address selects a device once it has been discovered.

## Engineering principles

- Follow hexagonal architecture (ports and adapters): the domain is pure, the application defines ports, adapters implement them.
- Work outside-in: BDD with Varar oaths for behaviour, then TDD with unit tests for the domain and application.
- Keep it simple (KISS): prefer the plainest design that satisfies the oath, and do not build for hypothetical needs (YAGNI).
- Don't repeat yourself (DRY): give each piece of knowledge one home, but tolerate duplication until the shared idea is clear.
- Avoid primitive obsession: a domain concept never crosses a function signature as a bare `String`, integer or float.
  Model it as a value object that validates on construction, so invalid values cannot exist (as `DeviceAddress`, `DoseRate` and `LoggingDuration` do).

## Protocol research

- Record UUIDs, packet formats, and protocol behavior in `specs/protocol.md` with the stated evidence level.
  Decompiled Android code is research input only; do not copy it into this repository.
