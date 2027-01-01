//! The `explain` command: says why and where an app crashed, from the file that the PS Vita saved.

mod crash_file;
mod program;

use std::path;

use anyhow::Context as _;

use crate::{
    build,
    explain::{
        crash_file::{CrashFile, Thread},
        program::Program,
    },
};

/// Callers further away than this rarely help.
const CALLER_COUNT: usize = 12;

pub fn explain_crash(crash_path: &path::Path, directory: &path::Path) -> anyhow::Result<()> {
    let app = build::find_compiled_app(directory)?;
    let program = Program::open(&app.elf_path)?;

    let crash = CrashFile::open(crash_path)?;
    let code_start = crash
        .find_code_start(&app.program_name)
        .with_context(|| format!("another app crashed, not {}", app.program_name))?;
    let thread = crash
        .find_crashed_thread()
        .context("the file does not say which part of the app crashed")?;

    println!(
        "{} crashed in the thread `{}`.",
        app.program_name,
        thread.name()
    );
    println!("\nWhy:\n  {}", describe_reason(thread.stop_reason));

    let place = match program.find_function(thread.next_instruction.wrapping_sub(code_start)) {
        Some(function) => function,
        None => crash.describe_place(thread.next_instruction),
    };
    println!("\nWhere:\n  {place}");

    println!("\nCalled by, the nearest first. Some may be left over from earlier calls:");
    for caller in find_callers(&crash, thread, &program, code_start) {
        println!("  {caller}");
    }

    println!("\nThe names are wrong if the app was built again after it was installed.");

    Ok(())
}

fn describe_reason(stop_reason: u32) -> String {
    let reason = match stop_reason {
        0x30002 => {
            "It reached an instruction that does not exist. Rust ends an app this way when it \
             cannot go on, such as without free memory."
        }
        0x30003 => "It called a function at an address where there is no code.",
        0x30004 => {
            "It used memory that is not there or not allowed, such as through a null pointer, or \
             because the stack of the thread is full."
        }
        0x60080 => "It divided by zero.",
        _ => return format!("The system stopped it for the reason {stop_reason:#x}."),
    };

    reason.to_string()
}

/// Each function that calls another one keeps the address where it goes on, first in a register and
/// then on the stack. So all addresses there that come right after a call are likely callers.
fn find_callers(
    crash: &CrashFile,
    thread: &Thread,
    program: &Program,
    code_start: u32,
) -> Vec<String> {
    let Some(registers) = crash.find_registers(thread) else {
        return Vec::new();
    };
    let (addresses_on_stack, _) = crash.read_memory_from(registers.stack_pointer).as_chunks();
    let addresses_on_stack = addresses_on_stack
        .iter()
        .map(|bytes| u32::from_le_bytes(*bytes));

    let mut callers: Vec<_> = [registers.return_address]
        .into_iter()
        .chain(addresses_on_stack)
        .map(|address| address.wrapping_sub(code_start))
        .filter(|position| program.is_after_call(*position))
        .filter_map(|position| program.find_function(position))
        .take(CALLER_COUNT)
        .collect();
    callers.dedup();

    callers
}
