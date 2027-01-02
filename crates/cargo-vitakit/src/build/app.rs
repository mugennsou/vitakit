//! Reads what `Cargo.toml` says about the app.

use std::{fs, path};

use anyhow::Context as _;
use cargo_metadata::camino;
use serde::Deserialize as _;

const SETTINGS_HELP: &str = r#"An app needs these lines in its Cargo.toml:

    [package.metadata.vita]
    title_id = "DEMO00001"
    title = "Demo"

The title_id is four capital letters and five digits, and must be different for each app."#;

pub struct App {
    pub directory: path::PathBuf,
    pub program_name: String,
    pub title_id: String,
    pub title: String,
    pub version: String,
    pub target_directory: camino::Utf8PathBuf,
    /// The same as the directory of the app, if the app is not in a workspace.
    pub workspace_directory: camino::Utf8PathBuf,
}

/// The `[package.metadata.vita]` table.
#[derive(serde::Deserialize)]
struct VitaSettings {
    title_id: String,
    title: String,
}

pub fn read_app(directory: &path::Path) -> anyhow::Result<App> {
    // TODO: On Windows this returns a path that starts with `\\?\`, which may not match the
    // paths from Cargo below. Use `dunce::canonicalize`.
    let directory = fs::canonicalize(directory)
        .with_context(|| format!("there is no directory {}", directory.display()))?;
    let manifest_path = directory.join("Cargo.toml");
    anyhow::ensure!(
        manifest_path.exists(),
        "there is no Cargo.toml in {}. {SETTINGS_HELP}",
        directory.display()
    );

    // Cargo also lists the other packages of the workspace that the app may be in.
    let metadata = cargo_metadata::MetadataCommand::new()
        .manifest_path(&manifest_path)
        .no_deps()
        .exec()?;
    let package = metadata
        .packages
        .iter()
        .find(|package| package.manifest_path == manifest_path)
        .with_context(|| {
            format!(
                "{} is a workspace. Name the directory of an app in it, such as apps/demo",
                directory.display()
            )
        })?;

    let settings = read_vita_settings(package)?;

    Ok(App {
        directory,
        program_name: find_program_name(package)?,
        title_id: settings.title_id,
        title: settings.title,
        version: package.version.to_string(),
        target_directory: metadata.target_directory,
        workspace_directory: metadata.workspace_root,
    })
}

fn read_vita_settings(package: &cargo_metadata::Package) -> anyhow::Result<VitaSettings> {
    let table = package.metadata.get("vita").with_context(|| {
        format!(
            "{} has no [package.metadata.vita]. {SETTINGS_HELP}",
            package.manifest_path
        )
    })?;
    let settings = VitaSettings::deserialize(table)
        .with_context(|| format!("{} is incomplete. {SETTINGS_HELP}", package.manifest_path))?;

    anyhow::ensure!(
        is_title_id(&settings.title_id),
        "{} is not a title_id. {SETTINGS_HELP}",
        settings.title_id
    );

    Ok(settings)
}

fn is_title_id(text: &str) -> bool {
    let Some((letters, digits)) = text.split_at_checked(4) else {
        return false;
    };

    letters.bytes().all(|byte| byte.is_ascii_uppercase())
        && digits.len() == 5
        && digits.bytes().all(|byte| byte.is_ascii_digit())
}

fn find_program_name(package: &cargo_metadata::Package) -> anyhow::Result<String> {
    let programs: Vec<_> = package
        .targets
        .iter()
        .filter(|target| target.is_bin())
        .collect();

    match programs.as_slice() {
        [program] => Ok(program.name.clone()),
        _ => anyhow::bail!("{} must have exactly one program", package.name),
    }
}
