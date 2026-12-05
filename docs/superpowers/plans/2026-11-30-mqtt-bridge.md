# BSG-001 MQTT Bridge Implementation Plan

**Goal:** Build a containerized Rust bridge that exposes one BSG-001's live dose rates and battery level to Gladys as MQTT sensors.

**Architecture:** Add the bridge as a second client beside the CLI, using the existing application and domain layers.
Move the Bluetooth adapter out of the CLI into a shared adapter crate that depends on the application only.
The CLI and the bridge never depend on each other; both depend on the shared adapter crate.
The bridge owns MQTT, configuration and deployment concerns; scheduling rules live in the domain and application.

This repository is mainly for the CLI; the bridge is an add-on kept here for simplicity.
The existing oaths under `specs/` and their bindings in `crates/cli/tests/oaths/` stay dedicated to the CLI.
The bridge gets its own oaths and its own Varar harness inside the bridge crate, run by its own `mise` task.

## Design

### The device is dedicated to the bridge

- The device is used permanently for home automation and for nothing else.
- On startup and after every reconnect, the bridge puts the device into measuring without recording, whatever state it finds.
- A recording run is stopped and a stopped device is started, so the records the device holds are erased.
- This is the intended behaviour, not an opt-in: it is documented as a consequence, not guarded against.
- A run without recording never ends by itself, so the bridge never handles the end of a run.
- Anyone who wants to use the device otherwise, including with the CLI, stops the bridge first.
- The bridge does not defer to manual changes made while it runs: it puts the device back into the required state.

### Reading once per device minute

These rules come from earlier protocol research: both dose fields are built from one-minute bins, and reading once a minute must neither count a bin twice nor skip one.

- Both dose fields change only at the boundary of the device's uptime minute, so the bridge reads once per device minute.
- Each wait is computed from the last reading: the time left to the next device minute plus a 3-second margin, so drift cannot build up.
- Each reading is labelled with its device minute, `uptime_s / 60`, and compared with the last one used:
  - the same minute is a duplicate and is discarded;
  - the next minute is published;
  - a later minute is published and the skipped minutes are logged as a gap, without reconstructing or replaying them;
  - an earlier minute is a new session, and tracking restarts.
- A restart nobody saw, where the new session already runs longer than the last minute seen, is caught by comparing device minutes elapsed with host minutes elapsed.

### What is valid after a start

These rules follow from earlier protocol research, which found that the pulse counter is not cleared when a session starts.

- The pulse counter builds up only while the device is stopped, and the first minute after a start holds all of it.
- After the bridge starts a stopped device, or detects a new session, it drops the first one-minute value and holds back the ten-minute average for ten minutes, until that minute has left it.
- Stopping a measuring device and starting it again at once accumulates nothing, but the same rule applies, as the safe default.

### What is published

- The ten-minute average dose rate and the one-minute dose rate, each in µSv/h, once per valid device minute, including repeated values.
- The one-minute dose rate is coarse: at background it jumps between 0.00 and 0.50 µSv/h.
  It is published anyway; the documentation warns that an alert on it needs a high threshold, and the choice is the user's.
- The battery level as the existing tool reports it, or "USB powered" when the device runs without cells (task 2).
- Old values are never retained, queued or replayed as current.

### Connections and failures

- The bridge runs until it is stopped, and recovers from failures by itself instead of exiting.
- The bridge keeps one connection open to the device and reads from it once per device minute; it disconnects only when it stops.
- The bridge keeps one connection open to the broker, with the client's keep-alive, instead of connecting for each message.
- Every read from the device has a timeout, and a read that fails or times out is treated as a lost connection, since BlueZ can drop a link without notice.
- When the device cannot be reached, or a command to it fails, the bridge reconnects and retries automatically, waiting longer after each failure up to a cap.
- When the broker cannot be reached, the bridge reconnects automatically in the same way.
- The two connections recover independently: a broker outage does not disconnect the device, and a device outage does not disconnect the broker.
- After the device reconnects, the bridge puts it back into the required state before publishing again.
- Readings taken while the broker is unreachable are dropped and logged, never queued and sent late.
- Each failure and recovery is logged once, not on every retry.
- Only a configuration error stops the bridge, at startup.

### Ports and value objects

- A wait/timer port beside `Clock`, so scheduling runs on fake time in the oaths and unit tests.
- A publisher port with a fake, so the oaths observe what the bridge publishes and can make the broker unreachable.
- A `DeviceMinute` value object for the device minute, and the duplicate, gap and restart rules in the domain or application.
- The bridge decides topics, payloads and discovery messages; the MQTT adapter only sends them, as the Bluetooth adapter only moves bytes.
- The MQTT adapter implements the publisher with an MQTT client crate, named and checked in task 8.

### Testing the bridge

- The bridge's oaths are end-to-end only: each example runs the bridge's entry point in-process with fake Bluetooth, a fake publisher and a fake clock.
- They describe outside behaviour only: what the bridge does to the device at startup and over time, and what reaches the broker.
- They contain no decision tables calling the domain directly and no protocol frames; the protocol stays specified by the CLI's `specs/protocol.md`.
- The device-minute and validity rules are unit-tested in the domain and application, and appear in the oaths only through their effect on what is published.
- The harness advances the fake clock instead of waiting, so examples spanning minutes run instantly.
- Because the MQTT adapter is thin, the oaths cover the topic, payload and discovery formatting through the fake publisher, without a real broker.
- Real hardware and a real broker are an explicit opt-in task, added only when a bridge example can run against them.

### Open questions

- Whether a restart nobody saw is detected on real hardware (task 1).
- The Gladys topic, payload and discovery contract, including what controls its live indicator (task 3).
- Whether a distroless image can reach BlueZ, since `btleplug` uses D-Bus and probably needs `libdbus-1` (task 5).
- Which MQTT client crate to use (task 8).
- Whether a connection held open to the device causes false pulses (task 1).

### Not supported

- USB power with cells fitted is untested and may be unsafe; the manual may advise against it.
  It is not tested and is documented as unsupported.

## Global constraints

- Preserve the dependency direction `adapters → application → domain` and the existing `no_std` and dependency restrictions on the application and domain crates.
- The CLI and the bridge never import from each other, and `mise run architecture` enforces it.
- Follow `AGENTS.md`: write executable oaths and bindings before production behaviour, run the failing Varar suite, then implement incrementally.
- Keep the bridge's oaths, bindings, Varar configuration and lock file apart from the CLI's, so neither suite runs the other's examples.
- Do not silently change existing CLI behaviour; the battery change in task 2 is a deliberate change with its own oath.
- Prominently document that starting the bridge stops any recording and erases stored records.
- Never publish invented, stale or replayed dose readings as current.
- Keep hardware-dependent tests opt-in and observe the dependency cooldown and lockfile rules.
- Use one complete sentence per line in Markdown.

## Review focus

- The bridge always reaches measuring without recording, from every state, and publishes nothing until it has.
- The bridge never exits on a device or broker failure, and its retries cannot spin without waiting.
- The first minute after a start never reaches MQTT, and neither does a ten-minute average that still contains it.
- Device-minute tracking distinguishes duplicates, gaps and restarted sessions without relying on fixed host-clock intervals.
- A Bluetooth or MQTT outage never causes old readings to be published as fresh.
- No code path lets the CLI and the bridge depend on each other.

## Task 1: Confirm restart detection and connection effects on hardware

**Inputs:** earlier protocol research and `specs/reading.md`.

1. With explicit hardware opt-in, stop and restart the device and cut its power while nothing is reading, then check that the device-minute rules above detect each new session.
2. With explicit hardware opt-in, compare the background pulse rate over several hours with a connection held open and with a connection per reading, since earlier research left open whether Bluetooth activity causes false pulses.
   At about 8 counts per hour, only a large difference is meaningful, so choose the duration from the rate and state the uncertainty.
3. Record verified findings and uncertainty in `specs/` as prose until they can be expressed as executable behaviour.

**Completion:** Evidence supports the restart-detection rule and the choice of a persistent device connection, or the disagreement is surfaced without inventing a rule.

## Task 2: Report USB power in the existing tool

**Likely files:** `specs/reading.md`, its bindings in `crates/cli/tests/oaths/`, the battery conversion in the domain.

1. Write oath examples for a device with cells, which reports a battery level, and a device without cells (ADC around `99`), which reports that it is USB powered.
2. Run the oaths, then implement the change in the domain with unit tests.
3. Document that the level is built for NiMH cells and that USB power with cells fitted is unsupported.

**Completion:** `bsg-001 read` reports a battery level or USB power, and the bridge can reuse the same domain concept.

## Task 3: Verify the Gladys MQTT contract

1. Inspect and test Gladys's Home Assistant discovery handling with a local broker and a Gladys version that supports it.
2. Verify discovery, naming, units and display of two generic numeric dose-rate features and a battery feature, including the USB-powered case.
3. Verify timestamps, repeated identical values, retained discovery messages, broker reconnects and what Gladys displays after readings stop.
4. Determine whether MQTT availability or another mechanism controls Gladys's live indicator.

**Completion:** Record a tested topic, payload and discovery contract that works with Gladys as it is today.

## Task 4: Share the Bluetooth adapter and separate the clients

**Likely files:** `Cargo.toml`, `crates/cli/src/adapters/`, a new shared adapter crate, a new bridge crate, `deny.toml` files, `mise.toml`, `.github/workflows/` and `AGENTS.md`.

1. Move the Bluetooth adapter into a shared adapter crate that depends on the application only, and leave terminal-specific code in the CLI.
2. Add or adapt tests exercising the shared boundary with fakes.
3. Create the bridge crate, depending on the shared adapter crate but not on the CLI.
4. Add the publisher port and the wait/timer port, with their fakes, so the oaths can check what the bridge publishes and when from the start.
   The MQTT adapter that implements the publisher comes in task 8.
5. Make `mise run architecture` fail if either client depends on the other, for example with a `deny.toml` per client that bans the other client crate.
6. Set up the bridge's Varar harness inside the bridge crate: its oath directory, a `harness = false` test target, its bindings, and its own Varar configuration and lock file, with one placeholder oath that runs green.
   The harness runs the bridge's entry point in-process with fake Bluetooth, a fake publisher and a fake clock, as described in "Testing the bridge".
7. Check how Varar finds its configuration and lock file, and make sure the root `varar.config.json` still covers only the CLI's oaths.
8. Add a `mise` task that runs the bridge's oaths against fakes, include it in `mise run check` and CI, and add a hardware opt-in task only when a bridge example can run against a real device.
9. Update the workspace layout in `AGENTS.md`, add the no-cross-import rule, and describe the bridge's oaths, harness and tasks beside the CLI's.
10. Run existing CLI tests, `mise run specs-e2e`, the bridge's oath task, and `mise run architecture`.

**Completion:** Both clients use the same Bluetooth implementation, neither can import the other, the bridge has a working oath harness of its own with a fake publisher and a fake clock, and existing CLI behaviour remains intact.

## Task 5: Spike the container's Bluetooth access

1. Build a minimal image of the bridge crate, preferably distroless, and check whether `btleplug` reaches BlueZ through the host's D-Bus system socket.
2. If `libdbus-1` or another library is missing, choose the smallest base image that provides it and record why.

**Completion:** The base image is chosen and its host requirements are known before the bridge is packaged.

## Task 6: Specify and implement bridge startup

**Likely files:** a bridge oath and its bindings in the bridge's harness, bridge and application code, and unit tests.

1. Write examples for a device already measuring without recording, a stopped device, a stopped device holding records, a recording run, an unreachable device, and a failed stop, start or verification.
2. Specify that a device already measuring without recording is left untouched, and every other state is switched to measuring without recording, erasing the records.
3. Specify that a failure is logged and retried, and that nothing is published until the device is verified in the required state.
4. Run the oaths and inspect the expected failures before production changes.
5. Implement the smallest application behaviour needed, with unit tests and fake device ports.
6. Run the oaths after each implementation step and review the bridge's Varar lock file.

**Completion:** Startup behaviour is verified and the erasure of stored records is documented.

## Task 7: Read at device-minute boundaries

1. Add the `DeviceMinute` value object.
2. Add oath examples for consecutive device minutes, unchanged values, duplicate reads, skipped minutes, read failures, a read that times out, a restarted device and a restart nobody saw, each observed through what is published.
3. Unit-test the same rules directly in the domain and application.
4. Implement the waits, the duplicate, gap and restart rules, and the validity rules after a start, as described in the design.
5. Keep the device connection open between reads, and treat a failed or timed-out read as a lost connection.
6. After a reconnect, put the device back into the required state and treat a restarted session as new, not continuous.

**Completion:** Publish at most once per valid device minute, log gaps, and do not claim perfect recovery during outages.

## Task 8: Publish measurements and battery over MQTT

1. Choose the MQTT client crate, respecting the three-day cooldown, and check it against the licence and advisory rules.
2. Write oaths for the contract established in task 3, covering discovery, both dose values, battery, broker outage and reconnection.
   Build topics, payloads and discovery messages in the bridge, outside the MQTT adapter, so the oaths cover them.
3. Publish each valid device-minute reading, including repeated values, without retaining or queuing old values.
4. Publish the battery level or USB power from task 2.
5. Implement the MQTT adapter with one persistent connection and keep-alive, and reconnect to the broker automatically and independently of the device, as described in "Connections and failures".
6. Implement availability messaging only to the extent its meaning and Gladys behaviour have been verified.
7. Validate configuration and keep credentials out of logs.

**Completion:** The bridge interoperates with the tested Gladys MQTT setup without a custom Gladys integration.

## Task 9: Package and document

1. Build the image chosen in task 5 from the bridge crate.
2. Verify host BlueZ access, required permissions, MQTT connectivity, clean shutdown and restart behaviour.
3. Document that the device is dedicated to the bridge, that starting the bridge erases stored records, and that the bridge must be stopped before using the device otherwise.
4. Document configuration, topics, discovery, battery reporting, unsupported USB power with cells, missing readings, measurement limitations, and the coarseness of the one-minute dose rate for alerts.
5. Run `mise run check`, `mise run audit`, `mise run secrets`, and the applicable container and Gladys integration checks.
6. Run real-device tests only with explicit hardware opt-in.

**Completion:** Provide a documented image and reproducible verification results, calling out any unverified hardware or Gladys behaviour.

## Follow-up, outside this plan

- Discuss with the Gladys project a generic radiation dose-rate category in `µSv/h`, its discovery metadata and fallback behaviour, after user approval before posting.
- Document the adapter-sharing caveat raised in that discussion once it is known.
