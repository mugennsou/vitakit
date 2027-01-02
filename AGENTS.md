# vitakit

`cargo vitakit build` turns Rust source into a PS Vita `.vpk` using only Rust tools. It must never need VitaSDK.

- `crates/cargo-vitakit`: the command, runs on the computer
- `crates/vitakit-gxm`: draws with the GPU of the Vita
- `crates/vitakit-scene`: has the camera, simple models and lights for three-dimensional scenes
- `crates/vitakit-fonts`: reads the fonts of the Vita and those that an app brings, and finds one for each character
- `crates/vitakit-input`: reads the buttons and the touch screen of the Vita
- `crates/vitakit-net`: makes HTTPS requests, and downloads files to the memory card of the Vita
- `crates/vitakit-system`: knows the folder where an app keeps its files, and the settings, the time and the battery of the Vita
- `crates/vitakit-log`: shows what apps log, and keeps it in a file on the Vita
- `crates/nsh-platform-vita`: runs apps made with NSH, a UI framework, on the Vita
- `apps/*`: Vita apps

## Rules

- Code is written to be read. A file reads from top to bottom in the order things happen, and a blank line separates steps.
- Each crate and each file has one job that fits in one sentence, and can be understood without reading the others. A crate may use another one for its job, but only in one direction, and it must not know who uses it. Helpers that make a crate easier to use are fine when they belong to its job. Otherwise they go where they are needed, such as in the app.
- Split a function when that makes it easier to read. Each part must be one meaningful step, named for what it does. Do not abbreviate names.
- Readable code matters more than short code. Never remove code just to have fewer lines.
- Put a blank line before a returned value, with or without `return`, in functions, closures, blocks and `match` arms. Bodies of a single line need none.
- `crates/cargo-vitakit/src` holds only `main.rs` and one entry file for each command. The files a command uses go in the folder of the same name.
- Write at most two path segments in code, not counting methods and enum variants. No `use` for names that have only two: `anyhow::Result`. For longer ones import the module: `use std::fs;`, then `fs::File`.
- From this crate, import types by name and functions by module. Import traits by name. Write `sce` functions without a prefix. No aliases except `as _`, and no `{self, X}`.
- Describe binary formats as structs with named fields, not as raw bytes.
- Put every file that a command generates in the `target` directory of the app's project, where developers see it and `cargo clean` removes it. Never hide files elsewhere, such as in the user's cache.
- Do not ask users to set environment variables, and do not assume that any are set or unset. A command sets what its child processes need by itself.
- Do not assume that the developer uses a certain operating system. Prefer the standard library and crates that work on macOS, Windows and Linux.
- Use a maintained crate before writing your own code.
- Crates that are not named after vitakit, such as `nsh-platform-vita`, do not recommend `vitakit-*` crates in comments or messages. They name the general interface instead, such as the crate `log`. Crates named after vitakit may mention each other.
- Build only what was asked. Ask when a requirement is unclear.
- Write everything in English. Only `README_CN` may be in Chinese.
- Write READMEs and test code only when asked.
- Do not use git worktrees. Switch branches in the main directory.
- Commit each feature separately.

## Check

    cargo fmt --check
    cargo clippy -p cargo-vitakit -- -D warnings
    cargo vitakit run apps/demo

Vita3K must show `hello vitakit`, and the terminal and the screen must show each button that is
pressed and each touch. The app runs until Vita3K is closed.
