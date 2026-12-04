mod capture;
mod cli;
mod client;
mod dictation;
mod indicator;
mod keyboard;
mod log;
mod server;
mod socket;
mod wayland;

use std::process::ExitCode;

use cli::{Command, USAGE};

fn main() -> ExitCode {
    let command = match cli::parse(std::env::args().skip(1)) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("dictate: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let result = match command {
        Command::Serve { model } => server::run(&model),
        Command::Record => client::record(),
        Command::Transcribe { language } => client::transcribe(language),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            log::err!("{err:#}");
            ExitCode::FAILURE
        }
    }
}
