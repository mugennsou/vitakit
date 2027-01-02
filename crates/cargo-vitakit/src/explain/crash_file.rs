//! Reads the file `psp2core-….psp2dmp` that the PS Vita saves when an app crashes.
//!
//! It is a compressed ELF file with the memory of the app, and with notes about its threads and
//! modules. Sony does not document them. The positions of the fields are those that
//! https://github.com/xyzz/vita-parse-core has found out. Those of the stack, the fault and the ids
//! come from the file of an app that crashed on purpose.

use std::{fs, io, io::Read as _, path};

use anyhow::Context as _;
use binrw::BinRead as _;
use object::{
    elf::{FileHeader32, PT_LOAD},
    read::elf::{FileHeader as _, ProgramHeader as _},
};

pub struct CrashFile {
    threads: Vec<Thread>,
    registers: Vec<Registers>,
    modules: Vec<Module>,
    /// The module that is the app itself.
    app_module_id: u32,
    memory: Vec<Memory>,
}

/// A part of the memory of the app.
struct Memory {
    address: u32,
    bytes: Vec<u8>,
}

#[binrw::binread]
#[br(little)]
struct ThreadsNote {
    _version: u32,
    #[br(temp)]
    count: u32,
    #[br(count = count)]
    threads: Vec<Thread>,
}

#[binrw::binread]
#[br(little)]
pub struct Thread {
    #[br(temp)]
    size: u32,
    id: u32,
    name: [u8; 32],
    /// The lowest address of the stack, which grows towards it.
    #[br(pad_before = 0x10)]
    pub stack_start: u32,
    /// 0 for the threads that did not crash.
    #[br(pad_before = 0x38)]
    pub stop_reason: u32,
    /// The address of the instruction that could not run.
    #[br(pad_before = 0x24, pad_after = i64::from(size) - 0xa0)]
    pub next_instruction: u32,
}

#[binrw::binread]
#[br(little)]
struct RegistersNote {
    _version: u32,
    #[br(temp)]
    count: u32,
    #[br(count = count)]
    registers: Vec<Registers>,
}

/// What the processor was working with in a thread.
#[binrw::binread]
#[br(little)]
pub struct Registers {
    #[br(temp)]
    size: u32,
    thread_id: u32,
    _values: [u32; 13],
    pub stack_pointer: u32,
    /// Where the function that called the current one goes on.
    pub return_address: u32,
    /// What was wrong with the memory that the thread used last. One bit is set if it was written.
    #[br(pad_before = i64::from(size) - 0x4c)]
    fault_status: u32,
    /// The address of that memory.
    pub fault_address: u32,
}

#[binrw::binread]
#[br(little)]
struct ModulesNote {
    _version: u32,
    #[br(temp)]
    count: u32,
    #[br(count = count)]
    modules: Vec<Module>,
}

/// The app itself, or a library of the system.
#[binrw::binread]
#[br(little)]
pub struct Module {
    #[br(pad_before = 0x24)]
    name: [u8; 28],
    /// Different for each build of an app.
    #[br(pad_before = 0x8)]
    pub id: u32,
    #[br(temp)]
    segment_count: u32,
    /// The first one has the code.
    #[br(count = segment_count, pad_after = 0x10)]
    segments: Vec<Segment>,
}

#[binrw::binread]
#[br(little)]
struct ProcessNote {
    #[br(pad_before = 0x3c)]
    app_module_id: u32,
}

#[binrw::binread]
#[br(little)]
struct Segment {
    _size: u32,
    _attributes: u32,
    address: u32,
    length: u32,
    _alignment: u32,
}

impl CrashFile {
    pub fn open(path: &path::Path) -> anyhow::Result<Self> {
        let file =
            fs::File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
        let mut bytes = Vec::new();
        flate2::read::GzDecoder::new(file)
            .read_to_end(&mut bytes)
            .with_context(|| format!("{} is not a crash file of a PS Vita", path.display()))?;

        Self::parse(&bytes)
    }

    fn parse(bytes: &[u8]) -> anyhow::Result<Self> {
        let header = FileHeader32::<object::LittleEndian>::parse(bytes)?;
        let endian = header.endian()?;

        let mut crash = Self {
            threads: Vec::new(),
            registers: Vec::new(),
            modules: Vec::new(),
            app_module_id: 0,
            memory: Vec::new(),
        };

        for segment in header.program_headers(endian, bytes)? {
            if segment.p_type(endian) == PT_LOAD {
                let content = segment.data(endian, bytes).ok();
                crash.memory.push(Memory {
                    address: segment.p_vaddr(endian),
                    bytes: content.context("the crash file is cut off")?.to_vec(),
                });
            }

            let Some(mut notes) = segment.notes(endian, bytes)? else {
                continue;
            };
            while let Some(note) = notes.next()? {
                let mut content = io::Cursor::new(note.desc());
                match note.name() {
                    b"THREAD_INFO" => crash.threads = ThreadsNote::read(&mut content)?.threads,
                    b"THREAD_REG_INFO" => {
                        crash.registers = RegistersNote::read(&mut content)?.registers;
                    }
                    b"MODULE_INFO" => crash.modules = ModulesNote::read(&mut content)?.modules,
                    b"PROCESS_INFO" => {
                        crash.app_module_id = ProcessNote::read(&mut content)?.app_module_id;
                    }
                    _ => {}
                }
            }
        }

        Ok(crash)
    }

    pub fn find_app(&self) -> Option<&Module> {
        self.modules
            .iter()
            .find(|module| module.id == self.app_module_id)
    }

    pub fn find_crashed_thread(&self) -> Option<&Thread> {
        self.threads.iter().find(|thread| thread.stop_reason != 0)
    }

    /// For an address that is not in the code of the app.
    pub fn describe_place(&self, address: u32) -> String {
        let module = self.modules.iter().find(|module| {
            module
                .segments
                .iter()
                .any(|segment| contains(segment.address, segment.length, address))
        });

        match module {
            Some(module) => format!("the module `{}`", module.name()),
            None => format!("{address:#x}, where there is no code"),
        }
    }

    pub fn find_registers(&self, thread: &Thread) -> Option<&Registers> {
        self.registers
            .iter()
            .find(|registers| registers.thread_id == thread.id)
    }

    /// From the address to the end of the part of the memory that it is in. Empty if the file does
    /// not have that part.
    pub fn read_memory_from(&self, address: u32) -> &[u8] {
        self.memory
            .iter()
            .find(|memory| contains(memory.address, memory.bytes.len() as u32, address))
            .map(|memory| &memory.bytes[(address - memory.address) as usize..])
            .unwrap_or_default()
    }
}

impl Module {
    pub fn name(&self) -> String {
        read_text(&self.name)
    }

    /// The Vita loads an app at a different address each time.
    pub fn find_code_start(&self) -> Option<u32> {
        self.segments.first().map(|segment| segment.address)
    }
}

impl Registers {
    pub fn was_writing(&self) -> bool {
        self.fault_status & 0x800 != 0
    }
}

impl Thread {
    pub fn name(&self) -> String {
        read_text(&self.name)
    }
}

fn contains(start: u32, length: u32, address: u32) -> bool {
    address
        .checked_sub(start)
        .is_some_and(|position| position < length)
}

/// The rest of the field is filled with zeros.
fn read_text(field: &[u8]) -> String {
    let text = field.split(|byte| *byte == 0).next().unwrap_or_default();

    String::from_utf8_lossy(text).into_owned()
}
