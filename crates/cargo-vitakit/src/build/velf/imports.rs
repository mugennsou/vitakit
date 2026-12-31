//! Reads which system functions the program calls.
//!
//! For each of them, VitaSDK's libraries contain a stub: a small piece of code that the
//! program calls, and that the Vita replaces with a jump to the real function.

use std::{collections, io};

use binrw::BinRead as _;
use object::{Object as _, ObjectSection as _};

use super::LinkedElf;

const FUNCTION_STUBS_PREFIX: &str = ".vitalink.fstubs.";
const VARIABLE_STUBS_PREFIX: &str = ".vitalink.vstubs.";

/// What a stub does until the Vita replaces it: `mvn r0, #0`, `bx lr` and `mov r0, r0`,
/// which return -1. The last four bytes are unused.
pub const UNRESOLVED_STUB: [u8; size_of::<ImportStub>()] = [
    0x00, 0x00, 0xE0, 0xE3, 0x1E, 0xFF, 0x2F, 0xE1, 0x00, 0x00, 0xA0, 0xE1, 0, 0, 0, 0,
];

/// A library of the system, and the functions that the program calls in it.
pub struct ImportedLibrary {
    pub name: String,
    pub id: u32,
    pub version: u16,
    pub flags: u16,
    pub functions: Vec<ImportedFunction>,
}

pub struct ImportedFunction {
    pub id: u32,
    pub stub_address: u32,
}

/// What VitaSDK's libraries put in the place of a stub.
#[binrw::binread]
#[br(little)]
#[repr(C)]
struct ImportStub {
    library_flags: u16,
    library_version: u16,
    library_id: u32,
    function_id: u32,
    _unused: u32,
}

impl ImportedLibrary {
    pub fn stub_addresses(&self) -> impl Iterator<Item = u32> {
        self.functions.iter().map(|function| function.stub_address)
    }
}

pub fn read_imported_libraries(elf: &LinkedElf) -> anyhow::Result<Vec<ImportedLibrary>> {
    let mut libraries = collections::BTreeMap::new();

    for section in elf.sections() {
        let section_name = section.name()?;
        anyhow::ensure!(
            !section_name.starts_with(VARIABLE_STUBS_PREFIX),
            "system variables are not supported: {section_name}"
        );
        let Some(library_name) = section_name.strip_prefix(FUNCTION_STUBS_PREFIX) else {
            continue;
        };

        let (stubs, _) = section.data()?.as_chunks::<{ size_of::<ImportStub>() }>();
        let stub_addresses = (section.address() as u32..).step_by(size_of::<ImportStub>());
        for (stub, stub_address) in stubs.iter().zip(stub_addresses) {
            let stub = ImportStub::read(&mut io::Cursor::new(stub))?;

            libraries
                .entry(stub.library_id)
                .or_insert_with(|| ImportedLibrary {
                    name: library_name.to_string(),
                    id: stub.library_id,
                    version: stub.library_version.max(1),
                    flags: stub.library_flags,
                    functions: Vec::new(),
                })
                .functions
                .push(ImportedFunction {
                    id: stub.function_id,
                    stub_address,
                });
        }
    }

    Ok(libraries.into_values().collect())
}
