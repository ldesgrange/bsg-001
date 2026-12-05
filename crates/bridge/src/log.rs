//! The port through which the bridge tells what it does to the device and what goes wrong.

/// Keeps the lines the bridge logs.
pub trait Log {
    /// Log one line, such as an error or what the bridge did.
    fn log(&self, line: &str);
}
