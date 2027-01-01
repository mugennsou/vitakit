//! The `explain` command: says why and where an app crashed, from the file that the PS Vita saved.

mod crash_file;
mod program;

use std::path;

use anyhow::Context as _;

use crate::{
    build,
    explain::{
        crash_file::{CrashFile, Registers, Thread},
        program::Program,
    },
};

/// Callers further away than this rarely help.
const CALLER_COUNT: usize = 12;

/// No memory is at the lowest addresses. An address there comes from a null pointer, and the distance
/// to the part of the value that was used.
const NULL_POINTER_END: u32 = 0x1000;

/// A function that has no space left on the stack uses memory this close to the end of its own.
const MAX_STACK_DISTANCE: u32 = 0x1000;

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
    let registers = crash
        .find_registers(thread)
        .context("the file does not say what the app was doing")?;

    println!(
        "{} crashed in the thread `{}`.",
        app.program_name,
        thread.name()
    );
    println!("\nWhy:\n  {}", describe_reason(thread, registers));

    let place = match program.find_function(thread.next_instruction.wrapping_sub(code_start)) {
        Some(function) => function,
        None => crash.describe_place(thread.next_instruction),
    };
    println!("\nWhere:\n  {place}");

    println!("\nCalled by, the nearest first. Some may be left over from earlier calls:");
    for caller in find_callers(&crash, registers, &program, code_start) {
        println!("  {caller}");
    }

    println!("\nThe names are wrong if the app was built again after it was installed.");

    Ok(())
}

/// The numbers are not documented. Those of memory faults have been checked with a real file.
fn describe_reason(thread: &Thread, registers: &Registers) -> String {
    let reason = match thread.stop_reason {
        0x30002 => {
            "It reached an instruction that does not exist. Rust ends an app this way when it \
             cannot go on, such as without free memory."
        }
        0x30003 => "It called a function at an address where there is no code.",
        0x30004 => return describe_memory_fault(thread, registers),
        0x60080 => "It divided by zero.",
        reason => return format!("The system stopped it for the reason {reason:#x}."),
    };

    reason.to_string()
}

fn describe_memory_fault(thread: &Thread, registers: &Registers) -> String {
    let address = registers.fault_address;
    let action = match registers.was_writing() {
        true => "wrote to",
        false => "read from",
    };

    let is_next_to_stack = address.saturating_add(MAX_STACK_DISTANCE) >= registers.stack_pointer;
    if address < NULL_POINTER_END {
        format!("It {action} the address {address:#x}, most likely through a null pointer.")
    } else if address < thread.stack_start && is_next_to_stack {
        "The stack of the thread is full. Functions call each other too deeply, or keep too much in \
         their variables."
            .to_string()
    } else {
        format!("It {action} the address {address:#x}, which it has no access to.")
    }
}

/// Each function that calls another one keeps the address where it goes on, first in a register and
/// then on the stack. So all addresses there that come right after a call are likely callers.
fn find_callers(
    crash: &CrashFile,
    registers: &Registers,
    program: &Program,
    code_start: u32,
) -> Vec<String> {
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
