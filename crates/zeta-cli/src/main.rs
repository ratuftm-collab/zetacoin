mod cli;
mod commands;
mod config;
mod error;
mod utils;

use crate::cli::{run, Args};
use clap::Parser;
use tracing_subscriber::filter::LevelFilter;

fn init_tracing(quiet: bool, verbose: u8) {
    let level = if quiet {
        LevelFilter::OFF
    } else {
        match verbose {
            0 => LevelFilter::INFO,
            1 => LevelFilter::DEBUG,
            _ => LevelFilter::TRACE,
        }
    };
    let subscriber = tracing_subscriber::fmt().with_max_level(level);
    let _ = subscriber.try_init();
}

#[tokio::main]
async fn main() {
    let args = Args::parse();
    init_tracing(args.quiet, args.verbose);

    if let Err(err) = run(args).await {
        eprintln!("error: {}", err);
        std::process::exit(1);
    }
}
