//! ZetaCoin CLI

use clap::Parser;

#[derive(Parser)]
#[command(name = "zeta-cli")]
#[command(about = "ZetaCoin Command Line Interface", long_about = None)]
struct Args {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Parser)]
enum Commands {
    /// Show node information
    Info,
    /// Show blockchain status
    Status,
}

fn main() {
    let args = Args::parse();

    match args.command {
        Some(Commands::Info) => {
            println!("ZetaCoin v0.1.0-alpha");
        }
        Some(Commands::Status) => {
            println!("Status: Ready");
        }
        None => {
            println!("Use --help for available commands");
        }
    }
}
