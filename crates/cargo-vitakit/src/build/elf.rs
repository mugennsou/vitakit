//! Compiles an app with Cargo and links it with the prebuilt files of the SDK.

use std::{env, io, path, process};

use anyhow::Context as _;
use cargo_metadata::camino;

use crate::build::{app::App, sdk};

const VITA_TARGET: &str = "armv7-sony-vita-newlibeabihf";

/// The Vita loads a program at any address, so the linker must keep the list of places
/// that contain addresses and must not add new ones to the code.
const RELOCATABLE_PROGRAM_OPTIONS: [&str; 8] = [
    "--emit-relocs",
    "--pic-veneer",
    "--target2=rel",
    "--image-base=0x81000000",
    "-zmax-page-size=0x10000",
    "-zseparate-loadable-segments",
    "-znorelro",
    "--no-rosegment",
];

/// Code that runs before and after `main`. The linker needs it in this order around the app.
const STARTUP_OBJECTS: [&str; 3] = ["crti.o", "crtbegin.o", "crt0.o"];
const SHUTDOWN_OBJECTS: [&str; 2] = ["crtend.o", "crtn.o"];

/// What Rust's standard library and the C library call.
const SYSTEM_LIBRARIES: [&str; 12] = [
    "gcc",
    "c",
    "SceIofilemgr_stub",
    "SceKernelModulemgr_stub",
    "SceKernelThreadMgr_stub",
    "SceLibKernel_stub",
    "SceNet_stub",
    "SceNetCtl_stub",
    "SceProcessmgr_stub",
    "SceRtc_stub",
    "SceSysmem_stub",
    "SceSysmodule_stub",
];

/// Packages with C code. Those on crates.io do not compile for the Vita, but this repository has
/// versions of them that do. Each comes with the line that makes an app use that version.
pub const REPLACED_PACKAGES: [(&str, &str); 2] = [
    (
        "ring",
        r#"ring = { git = "https://github.com/mugennsou/vitakit.git", branch = "vendor/ring-for-vita" }"#,
    ),
    (
        "libsqlite3-sys",
        r#"libsqlite3-sys = { git = "https://github.com/mugennsou/vitakit.git", branch = "vendor/sqlite-for-vita" } # for rusqlite 0.44"#,
    ),
];

const REPLACEMENT_HELP: &str = "

The app uses packages that do not compile for the Vita. Add these lines to the Cargo.toml of the
app, or to that of the workspace that the app is in, to get versions that do:

    [patch.crates-io]";

/// Returns the path of the compiled program, an ELF file.
pub fn compile_elf(app: &App) -> anyhow::Result<camino::Utf8PathBuf> {
    let sdk_directory = sdk::prepare_sdk(&app.target_directory)?;
    let linker = find_linker()?;

    let mut cargo = cargo_build_command(app, &sdk_directory, &linker)
        .stdout(process::Stdio::piped())
        .spawn()
        .context("cannot start cargo")?;
    let cargo_output = cargo.stdout.take().context("cargo has no output")?;

    let elf_path = read_elf_path(cargo_output)?;

    anyhow::ensure!(
        cargo.wait()?.success(),
        "{} does not compile{}",
        app.program_name,
        replacement_help(app)?
    );

    elf_path.context("cargo did not report the compiled program")
}

/// The program that the last build has left here.
pub fn find_last_elf(app: &App) -> camino::Utf8PathBuf {
    app.target_directory
        .join(VITA_TARGET)
        .join("release")
        .join(format!("{}.elf", app.program_name))
}

/// Says what to add to the app if it uses packages that do not compile for the Vita. Cargo only reads
/// this from the project that is built, so no package can do it for the app.
fn replacement_help(app: &App) -> anyhow::Result<String> {
    let metadata = cargo_metadata::MetadataCommand::new()
        .current_dir(&app.directory)
        .exec()?;
    let is_from_crates_io = |name: &str| {
        metadata.packages.iter().any(|package| {
            let source = package.source.as_ref();

            package.name == name && source.is_some_and(|source| source.is_crates_io())
        })
    };

    let missing_lines: Vec<&str> = REPLACED_PACKAGES
        .into_iter()
        .filter(|(name, _)| is_from_crates_io(name))
        .map(|(_, line)| line)
        .collect();
    if missing_lines.is_empty() {
        return Ok(String::new());
    }

    Ok(format!(
        "{REPLACEMENT_HELP}\n    {}",
        missing_lines.join("\n    ")
    ))
}

/// Rust from rustup brings the linker `rust-lld`. Other installations, such as Homebrew's,
/// need `ld.lld` from LLVM.
fn find_linker() -> anyhow::Result<String> {
    let rustc = process::Command::new("rustc")
        .args(["--print", "target-libdir"])
        .output()
        .context("cannot start rustc")?;
    let target_libdir = String::from_utf8(rustc.stdout)?;
    // TODO: On Windows the file is `rust-lld.exe`, so it is never found there. Add
    // `env::consts::EXE_SUFFIX` to the name.
    let rust_lld = path::Path::new(target_libdir.trim()).with_file_name("bin/rust-lld");

    if rust_lld.exists() {
        Ok(rust_lld.display().to_string())
    } else {
        Ok("ld.lld".to_string())
    }
}

fn cargo_build_command(
    app: &App,
    sdk_directory: &camino::Utf8Path,
    linker: &str,
) -> process::Command {
    let mut command = process::Command::new(env::var_os("CARGO").unwrap_or("cargo".into()));

    command
        .current_dir(&app.directory)
        .args(["build", "--release", "--target", VITA_TARGET])
        .args(["--bin", &app.program_name])
        .arg("--message-format=json-render-diagnostics")
        .env(
            "CARGO_ENCODED_RUSTFLAGS",
            rustc_flags(sdk_directory, linker),
        );

    // Rust has no compiled standard library for the Vita. Compiling it along with the app
    // is an unstable feature, which RUSTC_BOOTSTRAP allows in stable Rust.
    command
        .arg("-Zbuild-std=std,panic_abort")
        .env("RUSTC_BOOTSTRAP", "1")
        .env("CARGO_PROFILE_RELEASE_PANIC", "abort");

    // The linker cannot remove the symbols and keep the list of addresses. This is Cargo's
    // default, and applies even if the app's Cargo.toml says `strip = true`.
    command.env("CARGO_PROFILE_RELEASE_STRIP", "debuginfo");

    // vitasdk-sys looks for its libraries here.
    command.env("VITASDK", sdk_directory);

    command
}

/// The flags for rustc, in the form of `CARGO_ENCODED_RUSTFLAGS`.
fn rustc_flags(sdk_directory: &camino::Utf8Path, linker: &str) -> String {
    let mut flags = vec![
        "-Zunstable-options".to_string(),
        "-Clinker-flavor=gnu-lld".to_string(),
        format!("-Clinker={linker}"),
    ];
    flags.extend(
        linker_arguments(sdk_directory)
            .iter()
            .map(|argument| format!("-Clink-arg={argument}")),
    );

    // Cargo splits the variable at this character, so paths may contain spaces.
    flags.join("\u{1f}")
}

fn linker_arguments(sdk_directory: &camino::Utf8Path) -> Vec<String> {
    let library_directory = sdk_directory.join("arm-vita-eabi/lib");
    let sdk_object = |name: &str| format!("{library_directory}/{name}");

    let mut arguments = RELOCATABLE_PROGRAM_OPTIONS.map(String::from).to_vec();
    arguments.push(format!("--script={sdk_directory}/vita.ld"));

    arguments.extend(STARTUP_OBJECTS.map(sdk_object));

    // The libraries call each other, so the linker searches the group until nothing is missing.
    arguments.push(format!("-L{library_directory}"));
    arguments.push("--start-group".to_string());
    arguments.extend(SYSTEM_LIBRARIES.map(|library| format!("-l{library}")));
    arguments.push("--end-group".to_string());

    arguments.extend(SHUTDOWN_OBJECTS.map(sdk_object));

    arguments
}

/// Cargo reports each file it compiles as a line of JSON. The app is the only program.
fn read_elf_path(
    cargo_output: process::ChildStdout,
) -> anyhow::Result<Option<camino::Utf8PathBuf>> {
    let mut elf_path = None;
    for message in cargo_metadata::Message::parse_stream(io::BufReader::new(cargo_output)) {
        if let cargo_metadata::Message::CompilerArtifact(artifact) = message? {
            elf_path = artifact.executable.or(elf_path);
        }
    }

    Ok(elf_path)
}
