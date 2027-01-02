//! Finds the names of functions in the compiled program. The file that is installed on the PS Vita
//! does not have them.
//!
//! A position counts the bytes from the start of the code.

use std::{fs, path};

use anyhow::Context as _;
use object::{Object as _, ObjectSegment as _, ObjectSymbol as _};

use crate::build;

pub struct Program {
    /// Is also in the crash files of this build.
    pub module_id: u32,
    /// What the app writes to its log when it starts.
    pub version: Option<String>,
    functions: Vec<Function>,
    code: Vec<u8>,
}

struct Function {
    name: String,
    position: u32,
    length: u32,
}

impl Program {
    pub fn open(elf_path: &path::Path) -> anyhow::Result<Self> {
        let bytes =
            fs::read(elf_path).with_context(|| format!("cannot open {}", elf_path.display()))?;
        let elf = object::File::parse(&*bytes)
            .with_context(|| format!("{} is not an ELF file", elf_path.display()))?;

        let code = elf.segments().next().context("the program is empty")?;
        let functions = elf
            .symbols()
            .filter(|symbol| symbol.kind() == object::SymbolKind::Text)
            .map(|symbol| Function {
                name: readable_name(symbol.name().unwrap_or_default()),
                // The lowest bit only says which kind of instructions the function has.
                position: ((symbol.address() & !1) - code.address()) as u32,
                length: symbol.size() as u32,
            })
            .collect();

        Ok(Self {
            module_id: build::find_module_id(&bytes),
            version: build::read_version(&elf),
            functions,
            code: code.data()?.to_vec(),
        })
    }

    pub fn find_function(&self, position: u32) -> Option<String> {
        self.functions
            .iter()
            .find(|function| {
                let end = function.position + function.length;

                (function.position..end).contains(&position)
            })
            .map(|function| function.name.clone())
    }

    /// Whether the instruction before is a call. In an address where a function goes on, the lowest
    /// bit is set, as all code of an app has Thumb instructions.
    pub fn is_after_call(&self, position: u32) -> bool {
        let position = position as usize;
        let Some(before) = position
            .checked_sub(5)
            .and_then(|start| self.code.get(start..start + 4))
        else {
            return false;
        };
        let first = u16::from_le_bytes([before[0], before[1]]);
        let second = u16::from_le_bytes([before[2], before[3]]);

        // BL and BLX with the position of a function, and BLX with a register.
        let is_direct_call = first & 0xf800 == 0xf000 && second & 0xc000 == 0xc000;
        let is_call_by_register = second & 0xff87 == 0x4780;

        position % 2 == 1 && (is_direct_call || is_call_by_register)
    }
}

/// `_ZN4demo4main17h0123456789abcdefE` is `demo::main`.
fn readable_name(symbol_name: &str) -> String {
    format!("{:#}", rustc_demangle::demangle(symbol_name))
}
