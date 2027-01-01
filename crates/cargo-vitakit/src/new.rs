//! The `new` command: creates an app from the files in a directory of `templates`.

use std::{fs, path, process};

use anyhow::Context as _;

struct Template {
    /// Its file is not called `Cargo.toml`, as Cargo leaves directories with that file out when it
    /// publishes a package.
    manifest: &'static str,
    code: &'static str,
}

const DEMO_TEMPLATE: Template = Template {
    manifest: include_str!("../templates/demo/manifest.toml"),
    code: include_str!("../templates/demo/main.rs"),
};

const NSH_TEMPLATE: Template = Template {
    manifest: include_str!("../templates/nsh/manifest.toml"),
    code: include_str!("../templates/nsh/main.rs"),
};

pub fn create_app(directory: &path::Path, with_nsh: bool) -> anyhow::Result<()> {
    create_cargo_package(directory)?;

    let name = directory
        .file_name()
        .and_then(|name| name.to_str())
        .context("the directory has no name")?;
    let template = if with_nsh {
        NSH_TEMPLATE
    } else {
        DEMO_TEMPLATE
    };
    let manifest = template
        .manifest
        .replace("{name}", name)
        .replace("{title_id}", &random_title_id());

    fs::write(directory.join("Cargo.toml"), manifest)?;
    fs::write(directory.join("src/main.rs"), template.code)?;

    println!(
        "Created {name}. To run it:\n\n    cargo vitakit run {}",
        directory.display()
    );

    Ok(())
}

/// Cargo checks the name, and adds the package to the workspace and the Git repository that
/// it may be in.
fn create_cargo_package(directory: &path::Path) -> anyhow::Result<()> {
    let status = process::Command::new("cargo")
        .args(["new", "--quiet"])
        .arg(directory)
        .status()
        .context("cannot start cargo")?;

    anyhow::ensure!(
        status.success(),
        "cargo did not create {}",
        directory.display()
    );

    Ok(())
}

/// The Vita replaces an installed app that has the same id, so each app needs its own.
fn random_title_id() -> String {
    format!("VKIT{:05}", rand::random_range(0..100_000))
}
