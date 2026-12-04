//! The steps that check the protocol: frames, the replies to queries, the records and the frames each operation writes.
//!
//! None of them reads the world of the example: each sets up what it checks itself.

use std::collections::BTreeMap;

use bsg_001::adapters::cli::format_pulses;
use bsg_001_application::OperationError;
use bsg_001_application::logging::logging_state;
use bsg_001_application::read::read;
use bsg_001_application::records::records;
use bsg_001_application::run::{start, stop};
use bsg_001_application::set_name::set_name;
use bsg_001_domain::DeviceLabel;
use bsg_001_domain::logging::{Download, LoggingDuration, LoggingState, Run};
use bsg_001_domain::protocol::{Opcode, command_frame, decode_number, decode_text, encode_text, reply_content};
use bsg_001_domain::reading::{DoseRate, Reading};
use varar::{HandlerError, Steps};

use crate::fakes::{FakeDevice, FixedClock};
use crate::world::{ADDRESS, CLOCK, Row, World, block_on, frames, row_with, to_hex};

pub(crate) fn steps(steps: &mut Steps<World>) {
    framing_steps(steps);
    operation_steps(steps);
}

/// Dose rates as a list, or `none` when there are none.
fn listed(records: &[DoseRate]) -> String {
    if records.is_empty() {
        return "none".to_owned();
    }
    records.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
}

/// The dose rates of a list such as `0.05, 0.10`, or of `none`.
fn dose_rates(list: &str) -> Vec<DoseRate> {
    if list == "none" {
        return Vec::new();
    }
    let hundredths = |text: &str| text.replace('.', "").parse().expect("a dose rate with two decimal places");
    list.split(", ").map(|text| DoseRate::from_hundredths(hundredths(text))).collect()
}

fn from_hex(text: &str) -> Vec<u8> {
    text.split_whitespace().map(|byte| u8::from_str_radix(byte, 16).expect("a hexadecimal byte")).collect()
}

/// An example that failed because the operation did.
#[allow(clippy::needless_pass_by_value, reason = "`map_err` passes the error by value")]
fn failed(error: OperationError) -> HandlerError {
    HandlerError::new(error.to_string())
}

/// The opcode written in hexadecimal, such as `31`.
fn opcode(hex: &str) -> Opcode {
    u8::from_str_radix(hex, 16).ok().and_then(Opcode::from_byte).expect("the opcode of an operation")
}

/// How the tool frames commands and reads replies.
fn framing_steps(steps: &mut Steps<World>) {
    steps.sensor("The tool builds the frame for an opcode and a payload as shown.", |_world: World, row: Row| {
        let opcode = opcode(&row["opcode"]);
        Ok(row_with("frame", to_hex(&command_frame(opcode, &from_hex(&row["payload"])))))
    });
    steps.sensor("The tool takes the content of the reply to a query as shown.", |_world: World, row: Row| {
        let query = opcode(&row["query"]);
        let content = reply_content(query, &from_hex(&row["reply"])).map_or_else(|_| "rejected".to_owned(), to_hex);
        Ok(row_with("content", content))
    });
    steps.sensor("The tool turns text into bytes as shown.", |_world: World, row: Row| {
        let bytes = encode_text(&row["text"]).map_err(|error| HandlerError::new(error.to_string()))?;
        Ok(row_with("bytes", to_hex(&bytes)))
    });
    steps.sensor("The tool reads text from the start of some content as shown.", |_world: World, row: Row| {
        Ok(row_with("text", decode_text(&from_hex(&row["content"])).unwrap_or_else(|_| "rejected".to_owned())))
    });
    steps.sensor("The tool reads the number held in two bytes as shown.", |_world: World, row: Row| {
        let number = decode_number(&from_hex(&row["bytes"])).map_err(|error| HandlerError::new(error.to_string()))?;
        Ok(row_with("number", number.to_string()))
    });
    steps.sensor(
        "From each reply to the reading query, the tool reads the status, measuring time, average dose rate, last-minute dose rate¹ and battery sensor value shown.",
        |_world: World, row: Row| {
            let reply = from_hex(&row["reply"]);
            let reading = reply_content(Opcode::QueryReading, &reply)
                .and_then(Reading::decode)
                .map_err(|error| HandlerError::new(error.to_string()))?;
            Ok(BTreeMap::from([
                ("status".to_owned(), reading.status.to_string()),
                ("measuring time".to_owned(), reading.measuring_time.to_string()),
                ("average dose rate".to_owned(), reading.average.to_string()),
                (
                    "last-minute dose rate¹".to_owned(),
                    format!("{} {}", reading.one_minute(), format_pulses(reading.last_minute)),
                ),
                ("battery sensor".to_owned(), reading.battery_sensor.to_string()),
            ]))
        },
    );
    steps.sensor(
        "From each reply to the logging state query, the tool reads the logging duration, run started, record interval, records and checksum shown.",
        |_world: World, row: Row| {
            let reply = from_hex(&row["reply"]);
            let state = reply_content(Opcode::QueryLoggingState, &reply)
                .and_then(LoggingState::decode)
                .map_err(|error| HandlerError::new(error.to_string()))?;
            Ok(BTreeMap::from([
                ("logging duration".to_owned(), state.duration.to_string()),
                ("run started".to_owned(), state.started.map_or_else(|| "unknown".to_owned(), |time| time.to_string())),
                ("record interval".to_owned(), format!("{} minutes", state.interval_minutes)),
                ("records".to_owned(), state.records.to_string()),
                ("checksum".to_owned(), format!("{:02x}", state.checksum)),
            ]))
        },
    );
}

/// How the tool downloads and dates records, and the frames each operation writes.
fn operation_steps(steps: &mut Steps<World>) {
    steps.sensor(
        "Given the number of records, the tool reads from the packets the records shown.",
        |_world: World, row: Row| {
            let number = row["number"].parse().map_err(|_| HandlerError::new("A number of records is a number."))?;
            let mut download = Download::expecting(number);
            for packet in row["packets"].split(',') {
                download.receive(&from_hex(packet));
            }
            Ok(row_with("records", download.records().map_or_else(|_| "rejected".to_owned(), |records| listed(&records))))
        },
    );
    steps.sensor("The tool works out the checksum of the records shown.", |_world: World, row: Row| {
        let records = dose_rates(&row["records"]);
        let mut download = Download::expecting(u16::try_from(records.len()).expect("a few records"));
        for record in records {
            download.receive(&u16::try_from(record.hundredths()).expect("a dose rate that fits in two bytes").to_le_bytes());
        }
        Ok(row_with("checksum", format!("{:02x}", download.checksum())))
    });
    steps.sensor(
        "While it downloads the number of records shown, the tool reports the progress shown.",
        |_world: World, row: Row| {
            let number: usize = row["records"].parse().map_err(|_| HandlerError::new("A number of records is a number."))?;
            let mut device = FakeDevice::storing(ADDRESS).holding_records(&vec!["0.05".to_owned(); number]);
            let mut steps = Vec::new();
            block_on(records(&mut device, &mut |done, total| steps.push(format!("{done} of {total}")), &mut |_| {})).map_err(failed)?;
            Ok(row_with("progress", if steps.is_empty() { "none".to_owned() } else { steps.join(", ") }))
        },
    );
    steps.sensor("Of the records the device holds, the tool keeps those shown.", |_world: World, row: Row| {
        let state = block_on(logging_state(&mut FakeDevice::storing(ADDRESS))).map_err(failed)?;
        let kept: Vec<DoseRate> = Run::new(state, dose_rates(&row["device holds"])).records().map(|record| record.dose_rate).collect();
        Ok(row_with("tool keeps", listed(&kept)))
    });
    steps.sensor(
        "Given when the run started and its record interval, each record was recorded at the time shown.",
        |_world: World, row: Row| {
            let state = [row["run started"].clone(), row["record interval"].clone()];
            let device = FakeDevice::storing(ADDRESS).reporting_logging_state(&["10 days".to_owned(), state[0].clone(), state[1].clone(), "0".to_owned()]);
            let state = block_on(logging_state(&mut device.clone())).map_err(failed)?;
            let record = row["record"].parse().map_err(|_| HandlerError::new("A record is a number."))?;
            Ok(row_with("recorded at", state.recorded_at(record).to_string()))
        },
    );
    steps.sensor("The tool sends each time as the payload shown.", |_world: World, row: Row| {
        Ok(row_with("payload", to_hex(&FixedClock::showing(&row["time"]).time().bytes())))
    });
    steps.sensor("Each operation of the tool writes the frames shown, in order.", |_world: World, row: Row| {
        let mut device = FakeDevice::storing(ADDRESS);
        let arguments: Vec<&str> = row["operation"].split_whitespace().collect();
        match arguments.as_slice() {
            ["set-name", name] => {
                let label = DeviceLabel::new(*name).map_err(|error| HandlerError::new(error.to_string()))?;
                block_on(set_name(&mut device, &label, &mut drop)).map(drop).map_err(failed)?;
            }
            ["logging"] => block_on(logging_state(&mut device)).map(drop).map_err(failed)?,
            ["read"] => block_on(read(&mut device)).map(drop).map_err(failed)?,
            ["start", "--days", days] => {
                let duration = days
                    .parse()
                    .ok()
                    .and_then(LoggingDuration::of_run)
                    .ok_or_else(|| HandlerError::new(format!("A run lasts from 1 to {}.", LoggingDuration::LONGEST_KNOWN_RUN)))?;
                device = FakeDevice::stopped(ADDRESS);
                block_on(start(&mut device, duration, &FixedClock::showing(CLOCK), &mut |_| {})).map(drop).map_err(failed)?;
            }
            ["start", "--no-logging"] => {
                device = FakeDevice::stopped(ADDRESS);
                block_on(start(&mut device, LoggingDuration::OFF, &FixedClock::showing(CLOCK), &mut |_| {}))
                    .map(drop)
                    .map_err(failed)?;
            }
            ["stop"] => block_on(stop(&mut device, &mut |_| {})).map_err(failed)?,
            ["records"] => block_on(records(&mut device, &mut |_, _| {}, &mut |_| {})).map(drop).map_err(failed)?,
            _ => return Err(HandlerError::new(format!("No binding for the operation {}.", row["operation"]))),
        }
        Ok(row_with("frames", frames(&device)))
    });
}
