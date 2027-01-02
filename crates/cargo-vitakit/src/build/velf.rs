//! Converts the ELF file from the linker to a VELF, the variant of ELF that the Vita loads.
//!
//! A VELF has two things that an ELF lacks: a description of the module, which lists the
//! system functions it needs, and relocations in Sony's own format.
//!
//! The format follows vita-elf-create from https://github.com/vitasdk/vita-toolchain (MIT).

mod imports;
mod module_info;
mod relocations;

use std::{
    io,
    io::{Seek as _, Write as _},
};

use anyhow::Context as _;
use binrw::BinWrite as _;
use object::{
    Object as _, ObjectSection as _, ObjectSegment as _, read::elf, read::elf::ProgramHeader as _,
};
use sha2::Digest as _;

type LinkedElf<'data> = elf::ElfFile32<'data, object::LittleEndian>;

const ELF_IDENTIFICATION: [u8; 16] = *b"\x7fELF\x01\x01\x01\0\0\0\0\0\0\0\0\0";
const ELF_TYPE_SCE_RELOCATABLE: u16 = 0xFE04;
const ELF_MACHINE_ARM: u16 = 40;
const ELF_FLAGS_ARM_EABI5: u32 = 0x0500_0000;

const SEGMENT_TYPE_LOAD: u32 = 1;
const SEGMENT_TYPE_SCE_RELOCATIONS: u32 = 0x6000_0000;
const LARGEST_SEGMENT_ALIGNMENT: u32 = 0x1000;
/// Where a segment may start in the file.
const FILE_ALIGNMENT: u32 = 16;

/// The section that `vita.ld` leaves free for the description of the module.
const MODULE_INFO_SECTION: &str = ".vita_module_info";

pub struct Velf {
    pub header: ElfHeader,
    pub program_headers: Vec<ProgramHeader>,
    /// The contents that the program headers describe, in the same order.
    pub segment_contents: Vec<Vec<u8>>,
}

#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
pub struct ElfHeader {
    identification: [u8; 16],
    file_type: u16,
    machine: u16,
    version: u32,
    /// Where the module info is: the segment's number in the upper two bits, then the
    /// offset in it.
    module_info_location: u32,
    program_headers_offset: u32,
    section_headers_offset: u32,
    flags: u32,
    header_size: u16,
    program_header_size: u16,
    program_header_count: u16,
    section_header_size: u16,
    section_header_count: u16,
    section_names_index: u16,
}

#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
pub struct ProgramHeader {
    segment_type: u32,
    file_offset: u32,
    virtual_address: u32,
    physical_address: u32,
    file_size: u32,
    memory_size: u32,
    flags: u32,
    alignment: u32,
}

/// A part of the program that the Vita copies to memory: the code, or the data.
struct LoadedSegment {
    address: u32,
    memory_size: u32,
    flags: u32,
    alignment: u32,
    contents: Vec<u8>,
}

pub fn create_velf(elf_bytes: &[u8], module_name: &str) -> anyhow::Result<Velf> {
    let elf = LinkedElf::parse(elf_bytes)?;
    let mut segments = read_loaded_segments(&elf)?;

    let libraries = imports::read_imported_libraries(&elf)?;
    let module_info_section = elf
        .section_by_name(MODULE_INFO_SECTION)
        .context("the linker script left no space for the module info")?;
    let module_info = module_info::describe_module(
        &elf,
        &segments,
        &libraries,
        module_name,
        find_module_id(elf_bytes),
        module_info_section.address() as u32,
    )?;
    anyhow::ensure!(
        module_info.bytes.len() as u64 <= module_info_section.size(),
        "the app uses more system functions than the module info has space for"
    );

    let mut relocations = relocations::read_relocations(&elf, &segments)?;
    relocations.extend(relocations::relocate_pointers(&module_info, &segments)?);

    write_to_segment(&mut segments, module_info.address, &module_info.bytes)?;
    for stub_address in libraries
        .iter()
        .flat_map(|library| library.stub_addresses())
    {
        write_to_segment(&mut segments, stub_address, &imports::UNRESOLVED_STUB)?;
    }

    let module_info_segment = find_segment(&segments, module_info.address)?;
    let module_info_offset = module_info.address - segments[module_info_segment].address;

    Ok(assemble_velf(
        segments,
        relocations::encode_relocations(&relocations)?,
        (module_info_segment as u32) << 30 | module_info_offset,
    ))
}

/// A number that is different for each build. The Vita also writes it into its crash files.
pub fn find_module_id(elf_bytes: &[u8]) -> u32 {
    u32::from_le_bytes(*sha2::Sha256::digest(elf_bytes).first_chunk().unwrap())
}

fn read_loaded_segments(elf: &LinkedElf) -> anyhow::Result<Vec<LoadedSegment>> {
    elf.segments()
        .map(|segment| {
            let flags = segment.elf_program_header().p_flags(object::LittleEndian);

            Ok(LoadedSegment {
                address: segment.address() as u32,
                memory_size: segment.size() as u32,
                flags: flags.0,
                alignment: (segment.align() as u32).min(LARGEST_SEGMENT_ALIGNMENT),
                contents: segment.data()?.to_vec(),
            })
        })
        .collect()
}

/// Returns the number of the segment that an address is in. An address right behind a
/// segment counts too, as symbols mark the end of a segment that way. If the next segment
/// starts there, the address belongs to that one.
fn find_segment(segments: &[LoadedSegment], address: u32) -> anyhow::Result<usize> {
    segments
        .iter()
        .rposition(|segment| {
            (segment.address..=segment.address + segment.memory_size).contains(&address)
        })
        .with_context(|| format!("the address {address:#x} is in no segment"))
}

fn write_to_segment(
    segments: &mut [LoadedSegment],
    address: u32,
    bytes: &[u8],
) -> anyhow::Result<()> {
    let segment_index = find_segment(segments, address)?;
    let segment = &mut segments[segment_index];

    let start = (address - segment.address) as usize;
    segment
        .contents
        .get_mut(start..start + bytes.len())
        .with_context(|| format!("the file has no contents at {address:#x}"))?
        .copy_from_slice(bytes);

    Ok(())
}

fn assemble_velf(
    segments: Vec<LoadedSegment>,
    relocation_bytes: Vec<u8>,
    module_info_location: u32,
) -> Velf {
    let program_header_count = segments.len() + 1;
    let headers_size = size_of::<ElfHeader>() + program_header_count * size_of::<ProgramHeader>();
    let mut file_offset = (headers_size as u32).next_multiple_of(FILE_ALIGNMENT);

    let mut program_headers = Vec::new();
    let mut segment_contents = Vec::new();
    for segment in segments {
        let file_size = segment.contents.len() as u32;
        program_headers.push(ProgramHeader {
            segment_type: SEGMENT_TYPE_LOAD,
            file_offset,
            virtual_address: segment.address,
            physical_address: segment.address,
            file_size,
            memory_size: segment.memory_size,
            flags: segment.flags,
            alignment: segment.alignment,
        });
        segment_contents.push(segment.contents);
        file_offset = (file_offset + file_size).next_multiple_of(FILE_ALIGNMENT);
    }

    program_headers.push(ProgramHeader {
        segment_type: SEGMENT_TYPE_SCE_RELOCATIONS,
        file_offset,
        virtual_address: 0,
        physical_address: 0,
        file_size: relocation_bytes.len() as u32,
        memory_size: 0,
        flags: 0,
        alignment: 16,
    });
    segment_contents.push(relocation_bytes);

    let header = ElfHeader {
        identification: ELF_IDENTIFICATION,
        file_type: ELF_TYPE_SCE_RELOCATABLE,
        machine: ELF_MACHINE_ARM,
        version: 1,
        module_info_location,
        program_headers_offset: size_of::<ElfHeader>() as u32,
        section_headers_offset: 0,
        flags: ELF_FLAGS_ARM_EABI5,
        header_size: size_of::<ElfHeader>() as u16,
        program_header_size: size_of::<ProgramHeader>() as u16,
        program_header_count: program_header_count as u16,
        section_header_size: 0,
        section_header_count: 0,
        section_names_index: 0,
    };

    Velf {
        header,
        program_headers,
        segment_contents,
    }
}

/// Returns the VELF as a file of its own.
pub fn write_velf(velf: &Velf) -> anyhow::Result<Vec<u8>> {
    let mut file = io::Cursor::new(Vec::new());

    velf.header.write(&mut file)?;
    velf.program_headers.write_le(&mut file)?;

    for (program_header, contents) in velf.program_headers.iter().zip(&velf.segment_contents) {
        file.seek(io::SeekFrom::Start(program_header.file_offset.into()))?;
        file.write_all(contents)?;
    }

    Ok(file.into_inner())
}
