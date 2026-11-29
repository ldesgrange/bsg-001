//! The steps that check what the tool decides: the values it shows, and which names, timeouts and devices it accepts.
//!
//! None of them reads the world of the example: each sets up what it checks itself.

use bsg_001::adapters::bluetooth::{LiveSightings, Report};
use bsg_001::adapters::cli::{Cli, Command, DiscoveryDisplay};
use bsg_001_domain::logging::LoggingDuration;
use bsg_001_domain::reading::BatteryLevel;
use clap::{CommandFactory, Parser};
use varar::{HandlerError, Steps};

use crate::fakes::FakeDevice;
use crate::world::{ADDRESS, Attempt, COMMAND, Row, World, e2e_sensor, from_control_pictures, row_with, run_tool, skip};

pub(crate) fn steps(steps: &mut Steps<World>) {
    display_steps(steps);
    steps.sensor("For each number of days, a run records at the record interval shown.", |_world: World, row: Row| {
        let days = row["days"].parse().map_err(|_| HandlerError::new("A number of days is a number."))?;
        let interval = LoggingDuration::of_run(days).map_or_else(|| "refused".to_owned(), |duration| format!("{} minutes", duration.record_interval_minutes()));
        Ok(row_with("record interval", interval))
    });
    steps.sensor("Running `bsg-001 --help` lists the commands {string}.", |_world: World, _expected: String| {
        let help = Cli::try_parse_from(["bsg-001", "--help"]).err().expect("asking for help stops the command").to_string();
        let mut commands: Vec<_> = Cli::command()
            .get_subcommands()
            .map(|command| command.get_name().to_owned())
            .filter(|name| name != "help" && help.contains(name.as_str()))
            .collect();
        commands.sort();
        Ok(commands.join(", "))
    });
    steps.sensor(
        "Running `bsg-001 --version` prints {string} followed by the version it was built from.",
        |_world: World, _expected: String| {
            let printed = Cli::try_parse_from(["bsg-001", "--version"]).err().map_or_default(|stop| stop.to_string());
            // The name is all that is left once the version of the build is taken off, so the oath holds whatever the version is.
            let suffix = format!(" {}", env!("CARGO_PKG_VERSION"));
            Ok(printed.trim_end().strip_suffix(&suffix).unwrap_or(&printed).to_owned())
        },
    );
    steps.sensor("For each battery sensor value, the tool shows the percentage in this table.", |_world: World, row: Row| {
        let sensor = row["battery sensor"].parse().map_err(|_| HandlerError::new("A battery sensor value is a number."))?;
        Ok(row_with("percentage", BatteryLevel::from_sensor(sensor).to_string()))
    });
    e2e_sensor(
        steps,
        "The tool checks each name and gives its verdict before writing anything to the device.",
        |_world: World, row: Row| {
            let device = FakeDevice::storing(ADDRESS);
            let world = World {
                device: Some(device.clone()),
                address: Some(ADDRESS.to_owned()),
                ..World::default()
            };
            let session = match run_tool(&world, &[COMMAND, "set-name", "--address", ADDRESS, &row["name"]])? {
                Attempt::Ran(session) => session,
                Attempt::NotRun(reason) => return Err(skip(reason)),
            };
            let verdict = if session.success {
                "valid"
            } else {
                assert!(device.writes().is_empty(), "an invalid name was written to the device");
                "invalid"
            };
            Ok(row_with("verdict", verdict))
        },
    );
    e2e_sensor(
        steps,
        "When the device keeps the stored name shown, renaming it to ABCD fails with the error shown.",
        |_world: World, row: Row| {
            let world = World {
                device: Some(FakeDevice::keeping(ADDRESS, &from_control_pictures(&row["stored"]))),
                ..World::default()
            }
            .needing_fake("A device that keeps its name");
            let session = match run_tool(&world, &[COMMAND, "set-name", "--address", ADDRESS, "ABCD"])? {
                Attempt::Ran(session) => session,
                Attempt::NotRun(reason) => return Err(skip(reason)),
            };
            assert!(!session.success, "the rename succeeded");
            assert!(session.stdout.is_empty(), "a failed command printed {}", session.stdout);
            let error = session.stderr.lines().next_back().unwrap_or_default();
            Ok(row_with("error", error.strip_prefix("Error: ").unwrap_or(error)))
        },
    );
    steps.sensor(
        "Whether a device is seen depends on whether it was remembered and on what is reported during the scan.",
        |_world: World, row: Row| {
            let device = "a device";
            let remembered = if row["remembered"] == "yes" { vec![device] } else { Vec::new() };
            let mut sightings = LiveSightings::remembering(remembered);
            let mut seen = false;
            for reported in row["reported during the scan"].split(", ") {
                seen |= match reported {
                    "found" => sightings.report(&device, Report::Found),
                    "advertisement" => sightings.report(&device, Report::Advertisement),
                    "nothing" => false,
                    other => return Err(HandlerError::new(format!("A scan does not report {other}."))),
                };
            }
            Ok(row_with("seen", if seen { "yes" } else { "no" }))
        },
    );
    steps.sensor("Without `--timeout`, the scan lasts {string} seconds.", |_world: World, _expected: String| {
        let cli = Cli::try_parse_from([COMMAND, "discover"]).map_err(|error| HandlerError::new(error.to_string()))?;
        let Command::Discover { scan_duration } = cli.command else {
            return Err(HandlerError::new("discover was not read as the discover command."));
        };
        Ok(scan_duration.as_secs_f64().to_string())
    });
    steps.sensor("The tool checks each timeout and gives its verdict before scanning.", |_world: World, row: Row| {
        let accepted = Cli::try_parse_from(["bsg-001", "discover", &format!("--timeout={}", row["timeout"])]).is_ok();
        Ok(row_with("verdict", if accepted { "valid" } else { "invalid" }))
    });
}

/// Where discovery rewrites the lines it printed.
fn display_steps(steps: &mut Steps<World>) {
    steps.sensor(
        "Whether lines are updated in place depends on where the output goes and on the `TERM` variable:",
        |_world: World, row: Row| {
            let terminal = match row["output"].as_str() {
                "terminal" => true,
                "file" => false,
                other => return Err(HandlerError::new(format!("Output does not go to a {other}."))),
            };
            let term = Some(row["TERM"].as_str()).filter(|term| !term.is_empty());
            let in_place = DiscoveryDisplay::for_output(terminal, term) == DiscoveryDisplay::Terminal;
            Ok(row_with("updated in place", if in_place { "yes" } else { "no" }))
        },
    );
}
