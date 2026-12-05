# BSG-001

Command-line tools for the FTLab Wireless Smart Geiger BSG-001.

## Development

```bash
mise install
mise run check
```

`mise install` provisions the Rust toolchain and the other tools, downloads the crates, and registers the pre-commit and pre-push hooks.

The tool is written in Rust and executes the oaths in `specs/` with Varar.

The layers are crates of one Cargo workspace: `crates/domain`, `crates/application`, `crates/bluetooth`, the Bluetooth adapters, and `crates/cli`, the command line.
The MQTT bridge in `crates/bridge` is a second client beside the command line, with its own oaths; neither client depends on the other.
`mise run bridge-image` builds it as the container image `bsg-001-bridge:latest`, and [running the bridge](crates/bridge/specs/running.md) explains how to run it.

> **Warning:** the bridge takes the device over: it stops any recording and starts the device without recording, which erases the records the device holds, as [starting the bridge](crates/bridge/specs/startup.md) explains.

The compiler keeps each layer to the dependencies its manifest declares, and `mise run architecture` checks those dependencies against the allow list in each crate's `deny.toml`: the domain depends on nothing, and the application on the domain only.
Both crates are `#![no_std]`, so they cannot reach the clock, threads, files or the network through the standard library either.
Formatting uses a 180-column target, and dependency auditing (known vulnerabilities, licences and sources, configured in `deny.toml`) runs at pre-push or with `mise run audit`.

### Dependency cooldown

Cargo's native three-day package cooldown is configured in `.cargo/config.toml`.
Cargo preserves versions already recorded in `Cargo.lock` and does not apply the cooldown to `cargo install`.

Discover nearby Bluetooth devices without connecting to them:

```bash
cargo run -- discover
```

Read what a device is measuring right now, using the address that discovery printed:

```bash
cargo run -- read --address AA:BB:CC:DD:EE:FF
```

Show how a device is set up to record its measurements, and how many records it holds:

```bash
cargo run -- logging --address AA:BB:CC:DD:EE:FF
```

### Build and release

`mise run build` builds the command line as `target/release/bsg-001`.

Each release on GitHub has a Linux x86_64 archive of the binary, with its SHA-256 checksum and a provenance attestation.
On Linux, the binary talks to Bluetooth through BlueZ, which must be running.
To publish a version, set `version` in the root `Cargo.toml`, commit, then tag that commit with the same version and push the tag:

```bash
git tag v0.1.0
git push origin v0.1.0
```

The release workflow checks that the tag matches the version, runs `mise run check`, builds the binary and publishes the release.
Check where a downloaded archive comes from with `gh attestation verify <archive> --repo ldesgrange/bsg-001`.

## Device manual and executable specifications

Start with the [device manual](specs/index.md) for device behavior, protocol details, and tool usage.
Its terminal sessions and tables of cases are executable examples, run against fake Bluetooth devices by default.

`mise run specs-e2e` runs every oath in `specs/` against fake Bluetooth devices.
It needs no hardware.

After `mise run specs-e2e`, `mise run specs-report` writes the manual with the results of that run as a site in `target/specs-report/`.
Each example is framed in green when it passed and in red when it failed, and hovering a failed value shows the actual one.
The sentences of an example are coloured by its kind: e2e when it runs the `bsg-001` command, core when it checks the code directly.
A step binding is e2e when it is registered with `e2e_sensor` in `crates/cli/tests/oaths/`.
Each push to `main` publishes that site, with the results of its CI run, at <https://ldesgrange.github.io/bsg-001/>.
After `mise run bridge-specs-e2e`, `mise run bridge-specs-report` does the same for the bridge's oaths, in `target/bridge-specs-report/`.
Each push to `main` publishes it with the manual, at <https://ldesgrange.github.io/bsg-001/bridge/>.

`mise run coverage` measures which code the tests and the executable specifications run, and writes the report as a site in `target/coverage/html/`.
Each push to `main` whose specifications pass publishes it with the manual, at <https://ldesgrange.github.io/bsg-001/coverage/>.
The Bluetooth adapters run only against a real device, so they show as mostly uncovered; no minimum coverage is enforced.

To run the oaths against a real BSG-001 nearby, with the real Bluetooth adapters:

```bash
mise run specs-e2e-real
```

Examples that only a fake can reproduce are reported as ignored, each with the reason.
So are the examples of a device in another state than the real one: measuring or stopped, holding records or not.
Run the oaths again once the device is in the other state, for example after a run has recorded for twenty minutes, to cover them.
The rename examples do rename the device, and each is followed by a second rename that puts back the name the device advertised.

Every clean run of the oaths rewrites `varar.lock.json`: it records a hash of each oath and the line of each of its examples.
Any change to an oath, even to its prose, changes the lockfile, so commit the lockfile with the oath:

```bash
mise run specs-e2e
git diff -- varar.lock.json
```

A run fails with drift, and leaves the lockfile as it was, when a paragraph that was an example no longer matches any step.
Fix the step so it matches again; only if the paragraph is meant to become prose, accept the drift and review what it changed:

```bash
VARAR_UPDATE=1 mise run specs-e2e
git diff -- varar.lock.json
mise run specs-e2e
```


BSG-001 devices advertise a name beginning with `BLE_Gamma`.
Each device has its own Bluetooth address, which never changes.

### Set a device name

Rename a device using its address and a four-character ASCII letter-or-digit name:

```bash
cargo run -- set-name --address AA:BB:CC:DD:EE:FF ABCD
```

The address can also be set once in the `BSG_001_ADDRESS` environment variable.
Bluetooth backends may scan for the supplied address if necessary to connect.
The command reads the name back to verify the write.
The advertisement continues to show the old name until the device is power-cycled.
Avoid renaming during logging because it may reset the measuring-time counter.
`mise run specs-e2e-real` checks the rename and its readback, but not the power cycle.
To verify that by hand, run the command, power-cycle the device, and scan for `BLE_Gamma:ABCD`.
