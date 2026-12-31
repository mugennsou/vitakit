//! Lists the places in the program that contain addresses. The Vita loads each segment
//! wherever there is space, and then corrects these places.

use std::io;

use anyhow::Context as _;
use binrw::BinWrite as _;
use object::{Object as _, ObjectSection as _, ObjectSymbol as _, elf};

use super::{LinkedElf, LoadedSegment, module_info::ModuleInfo};

use crate::build::velf;

/// Tells the Vita to write the address `target_offset` in `target_segment` to the place
/// `place_offset` in `place_segment`.
pub struct Relocation {
    /// How the address is written, one of the `R_ARM_` numbers.
    kind: elf::RelocationType,
    place_segment: usize,
    place_offset: u32,
    target_segment: usize,
    target_offset: u32,
}

#[binrw::binwrite]
#[bw(little)]
struct EncodedRelocation {
    /// From the lowest bit: 4 bits that are 0 for this format, 4 bits for the target's
    /// segment, 8 bits for the kind, 4 bits for the segment of the place.
    kind_and_segments: u32,
    target_offset: u32,
    place_offset: u32,
}

/// What the linker noted down for `--emit-relocs`.
struct LinkerRelocation {
    kind: elf::RelocationType,
    place: u32,
    symbol: object::SymbolIndex,
    target_segment: usize,
}

/// What an instruction does that writes one half of an address to a register.
struct HalfAddress {
    register: u32,
    half: u32,
    is_upper: bool,
}

pub fn read_relocations(
    elf: &LinkedElf,
    segments: &[LoadedSegment],
) -> anyhow::Result<Vec<Relocation>> {
    let mut relocations = Vec::new();

    for section in elf.sections() {
        // Sections without an address, such as those for debuggers, are not loaded.
        if section.address() == 0 {
            continue;
        }

        let linker_relocations = read_linker_relocations(elf, segments, section.relocations())?;
        for (index, relocation) in linker_relocations.iter().enumerate() {
            let place = relocation.place;
            let place_segment = velf::find_segment(segments, place)?;

            // It stays the same wherever the segment is loaded.
            if is_distance(relocation.kind) && place_segment == relocation.target_segment {
                continue;
            }

            let target = match relocation.kind {
                elf::R_ARM_ABS32 | elf::R_ARM_TARGET1 => read_number(segments, place)?,
                elf::R_ARM_REL32 | elf::R_ARM_TARGET2 => {
                    place.wrapping_add(read_number(segments, place)?)
                }
                elf::R_ARM_MOVW_ABS_NC
                | elf::R_ARM_MOVT_ABS
                | elf::R_ARM_THM_MOVW_ABS_NC
                | elf::R_ARM_THM_MOVT_ABS => {
                    read_split_address(segments, &linker_relocations, index)?
                }
                kind => anyhow::bail!("relocation type {} at {place:#x} is not supported", kind.0),
            };

            relocations.push(Relocation::new(
                segments,
                relocation.kind,
                place,
                relocation.target_segment,
                target,
            )?);
        }
    }

    Ok(relocations)
}

/// The module info is not from the linker, so its pointers are not in the linker's list.
pub fn relocate_pointers(
    module_info: &ModuleInfo,
    segments: &[LoadedSegment],
) -> anyhow::Result<Vec<Relocation>> {
    module_info
        .pointer_addresses
        .iter()
        .map(|&place| {
            let start = (place - module_info.address) as usize;
            let pointer = module_info.bytes[start..]
                .first_chunk()
                .context("a pointer is outside the module info")?;
            let target = u32::from_le_bytes(*pointer);

            Relocation::new(
                segments,
                elf::R_ARM_ABS32,
                place,
                velf::find_segment(segments, target)?,
                target,
            )
        })
        .collect()
}

pub fn encode_relocations(relocations: &[Relocation]) -> anyhow::Result<Vec<u8>> {
    let mut bytes = io::Cursor::new(Vec::new());
    for relocation in relocations {
        let encoded = EncodedRelocation {
            kind_and_segments: (relocation.target_segment as u32) << 4
                | relocation.kind.0 << 8
                | (relocation.place_segment as u32) << 16,
            target_offset: relocation.target_offset,
            place_offset: relocation.place_offset,
        };
        encoded.write(&mut bytes)?;
    }

    Ok(bytes.into_inner())
}

impl Relocation {
    fn new(
        segments: &[LoadedSegment],
        kind: elf::RelocationType,
        place: u32,
        target_segment: usize,
        target: u32,
    ) -> anyhow::Result<Self> {
        let place_segment = velf::find_segment(segments, place)?;

        Ok(Self {
            kind,
            place_segment,
            place_offset: place - segments[place_segment].address,
            target_segment,
            target_offset: target.wrapping_sub(segments[target_segment].address),
        })
    }
}

/// Leaves out what the Vita has nothing to do for.
fn read_linker_relocations(
    elf: &LinkedElf,
    segments: &[LoadedSegment],
    section_relocations: impl Iterator<Item = (u64, object::Relocation)>,
) -> anyhow::Result<Vec<LinkerRelocation>> {
    let mut linker_relocations = Vec::new();

    for (place, relocation) in section_relocations {
        let object::RelocationFlags::Elf { r_type: kind } = relocation.flags() else {
            continue;
        };
        if matches!(kind, elf::R_ARM_NONE | elf::R_ARM_V4BX) {
            continue;
        }

        let object::RelocationTarget::Symbol(symbol) = relocation.target() else {
            continue;
        };
        // Missing optional symbols and plain numbers do not move with the program.
        let Some(target_segment) = find_symbol_segment(elf, segments, symbol)? else {
            continue;
        };

        linker_relocations.push(LinkerRelocation {
            kind,
            place: place as u32,
            symbol,
            target_segment,
        });
    }

    Ok(linker_relocations)
}

fn find_symbol_segment(
    elf: &LinkedElf,
    segments: &[LoadedSegment],
    symbol: object::SymbolIndex,
) -> anyhow::Result<Option<usize>> {
    let Some(section) = elf.symbol_by_index(symbol)?.section_index() else {
        return Ok(None);
    };
    let section_address = elf.section_by_index(section)?.address() as u32;

    velf::find_segment(segments, section_address).map(Some)
}

/// Whether the program contains the distance to the target instead of its address.
fn is_distance(kind: elf::RelocationType) -> bool {
    matches!(
        kind,
        elf::R_ARM_REL32
            | elf::R_ARM_TARGET2
            | elf::R_ARM_PREL31
            | elf::R_ARM_CALL
            | elf::R_ARM_JUMP24
            // The name of the `bl` instruction's type in this crate.
            | elf::R_ARM_THM_PC22
            | elf::R_ARM_THM_JUMP24
            | elf::R_ARM_THM_JUMP19
            | elf::R_ARM_THM_JUMP6
            | elf::R_ARM_THM_PC11
            | elf::R_ARM_THM_PC9
            | elf::R_ARM_THM_PC8
    )
}

fn read_number(segments: &[LoadedSegment], address: u32) -> anyhow::Result<u32> {
    let segment = &segments[velf::find_segment(segments, address)?];
    let start = (address - segment.address) as usize;
    let bytes = segment
        .contents
        .get(start..)
        .and_then(|contents| contents.first_chunk())
        .with_context(|| format!("the file has no contents at {address:#x}"))?;

    Ok(u32::from_le_bytes(*bytes))
}

/// Returns the whole address that the instruction at `index` writes one half of. The Vita
/// needs it for both halves, as moving the program can carry from the lower to the upper one.
///
/// `movw` writes the lower half of a register and `movt` the upper half. `movw` usually comes
/// first, but the compiler may swap them or move them apart.
fn read_split_address(
    segments: &[LoadedSegment],
    linker_relocations: &[LinkerRelocation],
    index: usize,
) -> anyhow::Result<u32> {
    let relocation = &linker_relocations[index];
    let this = read_half_address(segments, relocation)?;

    let find_other_half = |candidate: &LinkerRelocation| {
        let other = read_half_address(segments, candidate).ok()?;
        let belongs_together = candidate.symbol == relocation.symbol
            && other.register == this.register
            && other.is_upper != this.is_upper;

        belongs_together.then_some(other.half)
    };
    let find_before = || {
        linker_relocations[..index]
            .iter()
            .rev()
            .find_map(find_other_half)
    };
    let find_after = || linker_relocations[index..].iter().find_map(find_other_half);

    let other_half = if this.is_upper {
        find_before().or_else(find_after)
    } else {
        find_after().or_else(find_before)
    };
    let other_half = other_half
        .with_context(|| format!("half of the address at {:#x} is missing", relocation.place))?;

    if this.is_upper {
        Ok(this.half << 16 | other_half)
    } else {
        Ok(other_half << 16 | this.half)
    }
}

/// Takes a `movw` or `movt` instruction apart. The number in it is split into several fields.
fn read_half_address(
    segments: &[LoadedSegment],
    relocation: &LinkerRelocation,
) -> anyhow::Result<HalfAddress> {
    let instruction = read_number(segments, relocation.place)?;

    match relocation.kind {
        elf::R_ARM_MOVW_ABS_NC | elf::R_ARM_MOVT_ABS => {
            let bits_0_to_11 = instruction & 0xFFF;
            let bits_12_to_15 = instruction >> 16 & 0xF;

            Ok(HalfAddress {
                register: instruction >> 12 & 0xF,
                half: bits_12_to_15 << 12 | bits_0_to_11,
                is_upper: relocation.kind == elf::R_ARM_MOVT_ABS,
            })
        }

        elf::R_ARM_THM_MOVW_ABS_NC | elf::R_ARM_THM_MOVT_ABS => {
            // Thumb instructions of this size are stored as two halves, the upper one first.
            let instruction = instruction.rotate_left(16);
            let bits_0_to_7 = instruction & 0xFF;
            let bits_8_to_10 = instruction >> 12 & 0x7;
            let bit_11 = instruction >> 26 & 0x1;
            let bits_12_to_15 = instruction >> 16 & 0xF;

            Ok(HalfAddress {
                register: instruction >> 8 & 0xF,
                half: bits_12_to_15 << 12 | bit_11 << 11 | bits_8_to_10 << 8 | bits_0_to_7,
                is_upper: relocation.kind == elf::R_ARM_THM_MOVT_ABS,
            })
        }

        _ => anyhow::bail!("no half of an address at {:#x}", relocation.place),
    }
}
