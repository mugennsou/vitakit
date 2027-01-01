//! The `add` command: writes what a feature needs into the `Cargo.toml` of an app. What is there
//! already stays as it is, so running the command again changes nothing.

use std::{fs, path};

use anyhow::Context as _;
use toml_edit::{DocumentMut, Item, Table};

use crate::build;

struct Feature {
    name: &'static str,
    description: &'static str,
    /// Lines for `[dependencies]`.
    dependencies: &'static str,
    /// The package with C code among those that the dependencies need, if there is one.
    replaced_package: Option<&'static str>,
    first_step: &'static str,
}

const FEATURES: [Feature; 3] = [
    Feature {
        name: "database",
        description: "keep data in an SQLite database",
        dependencies: r#"
rusqlite = "0.44"
vitakit-system = { git = "https://github.com/mugennsou/vitakit.git" }
"#,
        replaced_package: Some("libsqlite3-sys"),
        first_step: r#"rusqlite::Connection::open(vitakit_system::app_folder()?.join("app.db"))"#,
    },
    Feature {
        name: "log",
        description: "see what the app logs, and why it stopped",
        dependencies: r#"
log = "0.4"
vitakit-log = { git = "https://github.com/mugennsou/vitakit.git" }
"#,
        replaced_package: None,
        first_step: "vitakit_log::start(), first in `main`",
    },
    Feature {
        name: "network",
        description: "make HTTPS requests and download files",
        dependencies: r#"
vitakit-net = { git = "https://github.com/mugennsou/vitakit.git" }
"#,
        replaced_package: Some("ring"),
        first_step: "vitakit_net::create_agent()",
    },
];

const REPLACEMENT_COMMENT: &str = "
# The C code of these packages is already compiled for the Vita.
";

pub fn list_features() {
    println!("Features to add with `cargo vitakit add <FEATURE>`:\n");
    for feature in &FEATURES {
        println!("  {:<10} {}", feature.name, feature.description);
    }
}

pub fn add_feature(name: &str, directory: &path::Path) -> anyhow::Result<()> {
    let feature = FEATURES
        .iter()
        .find(|feature| feature.name == name)
        .with_context(|| {
            format!("there is no feature {name}. `cargo vitakit add` lists those there are")
        })?;
    let app = build::read_app(directory)?;

    add_dependencies(&app.directory.join("Cargo.toml"), feature.dependencies)?;

    // Cargo only reads replacements in the outermost project.
    if let Some(package) = feature.replaced_package {
        let manifest_path = app.workspace_directory.join("Cargo.toml");
        add_replacement(manifest_path.as_std_path(), package)?;
    }

    println!(
        "{} has the feature {name}. Start with:\n\n    {}",
        app.program_name, feature.first_step
    );

    Ok(())
}

fn add_dependencies(manifest_path: &path::Path, lines: &str) -> anyhow::Result<()> {
    let mut manifest = read_manifest(manifest_path)?;
    let dependencies = manifest
        .entry("dependencies")
        .or_insert(Item::Table(Table::new()));

    add_missing_lines(dependencies, lines)?;

    Ok(fs::write(manifest_path, manifest.to_string())?)
}

fn add_replacement(manifest_path: &path::Path, package: &str) -> anyhow::Result<()> {
    let (_, line) = build::REPLACED_PACKAGES
        .into_iter()
        .find(|(name, _)| *name == package)
        .with_context(|| format!("there is no replacement for {package}"))?;

    let mut manifest = read_manifest(manifest_path)?;
    let replacements = manifest
        .entry("patch")
        .or_insert(Item::Table(create_outer_table()))
        .as_table_like_mut()
        .context("`patch` in Cargo.toml is not a table")?
        .entry("crates-io")
        .or_insert(Item::Table(create_replacement_table()));

    add_missing_lines(replacements, line)?;

    Ok(fs::write(manifest_path, manifest.to_string())?)
}

fn read_manifest(path: &path::Path) -> anyhow::Result<DocumentMut> {
    let text = fs::read_to_string(path)?;

    text.parse()
        .with_context(|| format!("cannot read {}", path.display()))
}

/// Without this, an empty `[patch]` would be above `[patch.crates-io]`.
fn create_outer_table() -> Table {
    let mut table = Table::new();
    table.set_implicit(true);

    table
}

fn create_replacement_table() -> Table {
    let mut table = Table::new();
    table.decor_mut().set_prefix(REPLACEMENT_COMMENT);

    table
}

/// Keeps the lines of the table in alphabetical order, if they are in that order.
fn add_missing_lines(table: &mut Item, lines: &str) -> anyhow::Result<()> {
    let table = table
        .as_table_like_mut()
        .context("the dependencies in Cargo.toml are not a table")?;
    let is_sorted = table.iter().map(|(name, _)| name).is_sorted();

    let new_lines: DocumentMut = lines.trim_start().parse()?;
    for (name, value) in new_lines.iter() {
        if !table.contains_key(name) {
            table.insert(name, value.clone());
        }
    }

    if is_sorted {
        table.sort_values();
    }

    Ok(())
}
