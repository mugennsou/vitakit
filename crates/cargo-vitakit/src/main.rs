//! The command line of `cargo vitakit`.

mod add;
mod build;
mod explain;
mod new;
mod run;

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
    /// Create an app that is ready to run
    New {
        /// The directory to create. Its name becomes the name of the app
        directory: path::PathBuf,

        /// Create an app with a user interface made with NSH
        #[arg(long)]
        nsh: bool,
    },

    /// Add what a feature needs to the Cargo.toml of an app
    Add {
        /// Without it, the features are listed
        feature: Option<String>,

        /// The directory with the app's Cargo.toml
        #[arg(default_value = ".")]
        directory: path::PathBuf,
    },

    /// Build an app into a .vpk
    Build {
        /// The directory with the app's Cargo.toml
        #[arg(default_value = ".")]
        directory: path::PathBuf,
    },

    /// Build an app and open it in the emulator Vita3K
    Run {
        /// The directory with the app's Cargo.toml
        #[arg(default_value = ".")]
        directory: path::PathBuf,

        /// Open it on a PS Vita that is connected with a USB cable instead
        #[arg(long)]
        usb: bool,
    },

    /// Say why and where an app crashed on a PS Vita
    Explain {
        /// The file psp2core-….psp2dmp, which the PS Vita has saved in ux0:data
        crash_file: path::PathBuf,

        /// The directory with the app's Cargo.toml
        #[arg(default_value = ".")]
        directory: path::PathBuf,
    },
}

fn main() -> anyhow::Result<()> {
    let CargoCommand::Vitakit(command) = CargoCommand::parse();

    match command {
        VitakitCommand::New { directory, nsh } => new::create_app(&directory, nsh),
        VitakitCommand::Add { feature, directory } => match feature {
            Some(feature) => add::add_feature(&feature, &directory),
            None => {
                add::list_features();

                Ok(())
            }
        },
        VitakitCommand::Build { directory } => build::build_app(&directory).map(drop),
        VitakitCommand::Run { directory, usb } => run::run_app(&directory, usb),
        VitakitCommand::Explain {
            crash_file,
            directory,
        } => explain::explain_crash(&crash_file, &directory),
    }
}
