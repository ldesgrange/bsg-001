//! The bridge's log, written to standard error, a line at a time.

use crate::Log;

pub struct StandardError;

impl Log for StandardError {
    fn log(&self, line: &str) {
        eprintln!("{line}");
    }
}
