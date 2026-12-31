//! The `new` command: creates an app from the files in `template`.

use std::{fs, path, process};

use anyhow::Context as _;

/// Not called `Cargo.toml`, as Cargo leaves directories with that file out when it publishes
/// a package.
const TEMPLATE_MANIFEST: &str = include_str!("../template/manifest.toml");
const TEMPLATE_CODE: &str = include_str!("../template/main.rs");

pub fn create_app(directory: &path::Path) -> anyhow::Result<()> {
    create_cargo_package(directory)?;

    let name = directory
        .file_name()
        .and_then(|name| name.to_str())
        .context("the directory has no name")?;
    let manifest = TEMPLATE_MANIFEST
        .replace("{name}", name)
        .replace("{title_id}", &random_title_id());

    fs::write(directory.join("Cargo.toml"), manifest)?;
    fs::write(directory.join("src/main.rs"), TEMPLATE_CODE)?;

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
