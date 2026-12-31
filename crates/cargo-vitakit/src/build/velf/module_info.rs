//! Describes the module for the Vita's loader: its name, where it starts, what it exports
//! and which system functions it imports.

use std::{io, mem};

use binrw::{BinWrite, meta};
use object::{Object as _, ObjectSection as _, ObjectSymbol as _};

use super::{LinkedElf, LoadedSegment, imports::ImportedLibrary};

use crate::build::velf;

const MODULE_VERSION: u16 = 0x0101;
const MODULE_INFO_VERSION: u8 = 6;
const NO_FUNCTION: u32 = u32::MAX;

const PROCESS_PARAMETERS_VERSION: u32 = 6;
const FIRMWARE_VERSION: u32 = 0x0357_0011;
const PROCESS_SETTING_COUNT: usize = 9;

/// The system finds these three exports by their ids, as they have no library name.
const MODULE_START_ID: u32 = 0x935C_D196;
const MODULE_INFO_ID: u32 = 0x6C22_24BA;
const PROCESS_PARAMETERS_ID: u32 = 0x70FB_A1E7;
const EXPORTS_WITHOUT_LIBRARY: u16 = 0x8000;

/// Set in an import whose library may be missing.
const WEAK_IMPORT: u16 = 8;

/// The finished description, and where it belongs in memory.
pub struct ModuleInfo {
    pub address: u32,
    pub bytes: Vec<u8>,
    /// Where the description contains addresses, which change with the place where the
    /// program is loaded.
    pub pointer_addresses: Vec<u32>,
}

/// `SceModuleInfo`. All places in it are offsets from the start of the segment.
#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
struct ModuleHeader {
    attributes: u16,
    version: u16,
    name: [u8; 27],
    info_version: u8,
    global_pointer: u32,
    exports_start: u32,
    exports_end: u32,
    imports_start: u32,
    imports_end: u32,
    module_id: u32,
    thread_storage_start: u32,
    thread_storage_file_size: u32,
    thread_storage_memory_size: u32,
    start_function: u32,
    stop_function: u32,
    unwind_index_start: u32,
    unwind_index_end: u32,
    unwind_table_start: u32,
    unwind_table_end: u32,
}

/// The start of `SceProcessParam`. Pointers to `PROCESS_SETTING_COUNT` settings follow.
#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
struct ProcessParametersHeader {
    size: u32,
    magic: [u8; 4],
    version: u32,
    firmware_version: u32,
}

#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
struct LibraryExport {
    size: u16,
    version: u16,
    flags: u16,
    function_count: u16,
    variable_count: u32,
    thread_variable_count: u32,
    library_id: u32,
    library_name: u32,
    ids: u32,
    addresses: u32,
}

#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
struct LibraryImport {
    size: u16,
    version: u16,
    flags: u16,
    function_count: u16,
    variable_count: u32,
    thread_variable_count: u32,
    library_id: u32,
    library_name: u32,
    unused: u32,
    function_ids: u32,
    function_stubs: u32,
    variable_ids: u32,
    variable_stubs: u32,
    thread_variable_ids: u32,
    thread_variable_stubs: u32,
}

impl ModuleInfo {
    /// Adds a value at the end and returns its address.
    fn append<Value>(&mut self, value: &Value) -> anyhow::Result<u32>
    where
        Value: for<'arguments> BinWrite<Args<'arguments> = ()> + meta::WriteEndian,
    {
        let address = self.address + self.bytes.len() as u32;
        self.bytes.extend(to_bytes(value)?);

        Ok(address)
    }

    fn append_numbers(&mut self, numbers: impl IntoIterator<Item = u32>) -> u32 {
        let address = self.address + self.bytes.len() as u32;
        self.bytes
            .extend(numbers.into_iter().flat_map(u32::to_le_bytes));

        address
    }

    /// A pointer that is 0 points to nothing, so it stays 0 wherever the program is loaded.
    fn append_pointers(&mut self, pointers: impl IntoIterator<Item = u32>) -> u32 {
        let address = self.address + self.bytes.len() as u32;
        for pointer in pointers {
            let pointer_address = self.append_numbers([pointer]);
            if pointer != 0 {
                self.pointer_addresses.push(pointer_address);
            }
        }

        address
    }

    /// Adds a text with a zero at its end, and more of them until the next value is aligned.
    fn append_text(&mut self, text: &str) -> u32 {
        let address = self.address + self.bytes.len() as u32;
        self.bytes.extend(text.bytes());
        self.bytes.push(0);
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);

        address
    }
}

/// Builds the description for `address`. It starts with the module header, which is filled
/// in last because it tells where everything else is.
pub fn describe_module(
    elf: &LinkedElf,
    segments: &[LoadedSegment],
    libraries: &[ImportedLibrary],
    module_name: &str,
    module_id: u32,
    address: u32,
) -> anyhow::Result<ModuleInfo> {
    let mut module_info = ModuleInfo {
        address,
        bytes: vec![0; size_of::<ModuleHeader>()],
        pointer_addresses: Vec::new(),
    };

    let process_parameters = append_process_parameters(&mut module_info, elf)?;
    let start_function = elf.entry() as u32;
    let exports = append_exports(
        &mut module_info,
        [
            (MODULE_START_ID, start_function),
            (MODULE_INFO_ID, address),
            (PROCESS_PARAMETERS_ID, process_parameters),
        ],
    )?;
    let imports = append_imports(&mut module_info, libraries)?;

    let segment_address = segments[velf::find_segment(segments, address)?].address;
    let unwind_index = section_range(elf, ".ARM.exidx", segment_address);
    let unwind_table = section_range(elf, ".ARM.extab", segment_address);
    let header = ModuleHeader {
        attributes: 0,
        version: MODULE_VERSION,
        name: shorten_module_name(module_name),
        info_version: MODULE_INFO_VERSION,
        global_pointer: 0,
        exports_start: exports - segment_address,
        exports_end: exports + size_of::<LibraryExport>() as u32 - segment_address,
        imports_start: imports - segment_address,
        imports_end: imports + (libraries.len() * size_of::<LibraryImport>()) as u32
            - segment_address,
        module_id,
        thread_storage_start: 0,
        thread_storage_file_size: 0,
        thread_storage_memory_size: 0,
        start_function: start_function - segment_address,
        stop_function: NO_FUNCTION,
        unwind_index_start: unwind_index.0,
        unwind_index_end: unwind_index.1,
        unwind_table_start: unwind_table.0,
        unwind_table_end: unwind_table.1,
    };
    module_info.bytes[..size_of::<ModuleHeader>()].copy_from_slice(&to_bytes(&header)?);

    Ok(module_info)
}

/// An app can change settings of its main thread by defining variables with these names.
fn append_process_parameters(module_info: &mut ModuleInfo, elf: &LinkedElf) -> anyhow::Result<u32> {
    let variable_or_zero = |name: &str| {
        elf.symbol_by_name(name)
            .map_or(0, |symbol| symbol.address() as u32)
    };
    let process_name = 0;
    let sony_c_library_settings = 0;
    let unused = 0;
    let settings: [u32; PROCESS_SETTING_COUNT] = [
        variable_or_zero("sceUserMainThreadName"),
        variable_or_zero("sceUserMainThreadPriority"),
        variable_or_zero("sceUserMainThreadStackSize"),
        variable_or_zero("sceUserMainThreadAttribute"),
        process_name,
        variable_or_zero("sceKernelPreloadModuleInhibit"),
        variable_or_zero("sceUserMainThreadCpuAffinityMask"),
        sony_c_library_settings,
        unused,
    ];

    let address = module_info.append(&ProcessParametersHeader {
        size: (size_of::<ProcessParametersHeader>() + size_of_val(&settings)) as u32,
        magic: *b"PSP2",
        version: PROCESS_PARAMETERS_VERSION,
        firmware_version: FIRMWARE_VERSION,
    })?;
    module_info.append_pointers(settings);

    Ok(address)
}

/// Adds the exports, each an id and an address. The first one is a function, the others are
/// variables.
fn append_exports(module_info: &mut ModuleInfo, exports: [(u32, u32); 3]) -> anyhow::Result<u32> {
    let ids = module_info.append_numbers(exports.map(|(id, _)| id));
    let addresses = module_info.append_pointers(exports.map(|(_, address)| address));

    let export_address = module_info.append(&LibraryExport {
        size: size_of::<LibraryExport>() as u16,
        version: 0,
        flags: EXPORTS_WITHOUT_LIBRARY,
        function_count: 1,
        variable_count: exports.len() as u32 - 1,
        thread_variable_count: 0,
        library_id: 0,
        library_name: 0,
        ids,
        addresses,
    })?;
    module_info.pointer_addresses.extend([
        export_address + mem::offset_of!(LibraryExport, ids) as u32,
        export_address + mem::offset_of!(LibraryExport, addresses) as u32,
    ]);

    Ok(export_address)
}

/// Adds what the imports point to, then the imports themselves, one after the other.
fn append_imports(
    module_info: &mut ModuleInfo,
    libraries: &[ImportedLibrary],
) -> anyhow::Result<u32> {
    let mut imports = Vec::new();
    for library in libraries {
        imports.push(LibraryImport {
            size: size_of::<LibraryImport>() as u16,
            version: library.version,
            flags: library.flags & WEAK_IMPORT,
            function_count: library.functions.len() as u16,
            variable_count: 0,
            thread_variable_count: 0,
            library_id: library.id,
            library_name: module_info.append_text(&library.name),
            unused: 0,
            function_ids: module_info
                .append_numbers(library.functions.iter().map(|function| function.id)),
            function_stubs: module_info.append_pointers(library.stub_addresses()),
            variable_ids: 0,
            variable_stubs: 0,
            thread_variable_ids: 0,
            thread_variable_stubs: 0,
        });
    }

    let imports_address = module_info.address + module_info.bytes.len() as u32;
    for import in imports {
        let import_address = module_info.append(&import)?;
        module_info.pointer_addresses.extend([
            import_address + mem::offset_of!(LibraryImport, library_name) as u32,
            import_address + mem::offset_of!(LibraryImport, function_ids) as u32,
            import_address + mem::offset_of!(LibraryImport, function_stubs) as u32,
        ]);
    }

    Ok(imports_address)
}

/// Where a section starts and ends in its segment, or zeros if the program does not have it.
fn section_range(elf: &LinkedElf, section_name: &str, segment_address: u32) -> (u32, u32) {
    let Some(section) = elf.section_by_name(section_name) else {
        return (0, 0);
    };
    let start = section.address() as u32 - segment_address;

    (start, start + section.size() as u32)
}

/// Crash dumps show the name. It has space for 26 bytes and a zero.
fn shorten_module_name(module_name: &str) -> [u8; 27] {
    let mut short_name = [0; 27];
    for (target, byte) in short_name[..26].iter_mut().zip(module_name.bytes()) {
        *target = byte;
    }

    short_name
}

fn to_bytes<Value>(value: &Value) -> anyhow::Result<Vec<u8>>
where
    Value: for<'arguments> BinWrite<Args<'arguments> = ()> + meta::WriteEndian,
{
    let mut bytes = io::Cursor::new(Vec::new());
    value.write(&mut bytes)?;

    Ok(bytes.into_inner())
}
