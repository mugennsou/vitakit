//! The command line of `cargo vitakit`.

mod build;

use std::path;

use clap::Parser as _;

/// Cargo starts this program as `cargo-vitakit vitakit build`, so `vitakit` is itself a
/// subcommand here.
#[derive(clap::Parser)]
#[command(name = "cargo", bin_name = "cargo")]
enum CargoCommand {
    #[command(subcommand, version, about)]
    Vitakit(VitakitCommand),
}

#[derive(clap::Subcommand)]
enum VitakitCommand {
    /// Build an app into a .vpk
    Build {
        /// The directory with the app's Cargo.toml
        #[arg(default_value = ".")]
        directory: path::PathBuf,
    },
}

fn main() -> anyhow::Result<()> {
    let CargoCommand::Vitakit(command) = CargoCommand::parse();

    match command {
        VitakitCommand::Build { directory } => build::build_app(&directory),
    }
}
