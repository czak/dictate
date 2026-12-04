//! Minimal leveled logging to stderr. The level label is coloured when stderr
//! is a terminal, and plain otherwise (for example under a service manager).

use std::fmt::Arguments;
use std::io::{self, IsTerminal, Write};

const RESET: &str = "\x1b[0m";

pub fn emit(color: &str, label: &str, message: Arguments) {
    let stderr = io::stderr();
    let result = if stderr.is_terminal() {
        writeln!(stderr.lock(), "{color}{label:<7}{RESET} {message}")
    } else {
        writeln!(stderr.lock(), "{label:<7} {message}")
    };
    // There is nowhere left to report a failure to write to stderr.
    let _ = result;
}

macro_rules! info {
    ($($arg:tt)*) => {
        $crate::log::emit("\x1b[36m", "info", format_args!($($arg)*))
    };
}

macro_rules! warning {
    ($($arg:tt)*) => {
        $crate::log::emit("\x1b[33m", "warning", format_args!($($arg)*))
    };
}

macro_rules! err {
    ($($arg:tt)*) => {
        $crate::log::emit("\x1b[1;31m", "err", format_args!($($arg)*))
    };
}

pub(crate) use {err, info, warning};
