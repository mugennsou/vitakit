//! Creates `eboot.bin` by wrapping the VELF in a SELF, the container for signed programs.
//! Vitas that run homebrew accept one without a valid signature, which is called a fake SELF.
//!
//! The format follows vita-make-fself from https://github.com/vitasdk/vita-toolchain (MIT).

use std::{
    io,
    io::{Seek as _, Write as _},
};

use binrw::BinWrite as _;
use sha2::Digest as _;

use crate::build::{
    velf,
    velf::{ElfHeader, ProgramHeader, Velf},
};

const HEADERS_SIZE: u32 = 0x1000;
const SEGMENT_ALIGNMENT: usize = 16;

const APP_INFO_OFFSET: u32 = 0x80;
const ELF_HEADER_OFFSET: u32 = 0xA0;
/// Right behind the ELF header, rounded up to a multiple of 16.
const PROGRAM_HEADERS_OFFSET: u32 = 0xE0;

/// The permissions of a normal app.
const NORMAL_APP_PERMISSIONS: u64 = 0x2F00_0000_0000_0002;
const SELF_TYPE_APP: u32 = 8;

const DIGEST_CONSTANT: [u8; 20] = [
    0x62, 0x7C, 0xB1, 0x80, 0x8A, 0xB9, 0x38, 0xE3, 0x2C, 0x8C, 0x09, 0x17, 0x08, 0x72, 0x6A, 0x57,
    0x9E, 0x25, 0x86, 0xE4,
];

/// Everything before the segments.
#[binrw::binwrite]
#[bw(little)]
struct SelfHeaders {
    header: SelfHeader,
    app_info: AppInfo,
    elf_header: ElfHeader,
    #[bw(align_before = 16)]
    program_headers: Vec<ProgramHeader>,
    segment_infos: Vec<SegmentInfo>,
    version_info: VersionInfo,
    digest: DigestControl,
    store: StoreControl,
    memory: MemoryControl,
    shared_secret: SharedSecretControl,
}

#[binrw::binwrite]
#[bw(little, magic = b"SCE\0")]
struct SelfHeader {
    version: u32,
    sdk_type: u16,
    header_type: u16,
    metadata_offset: u32,
    headers_size: u64,
    elf_file_size: u64,
    self_file_size: u64,
    unknown: u64,
    self_offset: u64,
    app_info_offset: u64,
    elf_header_offset: u64,
    program_headers_offset: u64,
    section_headers_offset: u64,
    segment_infos_offset: u64,
    version_info_offset: u64,
    controls_offset: u64,
    controls_size: u64,
    unused: u64,
}

#[binrw::binwrite]
#[bw(little)]
struct AppInfo {
    permissions: u64,
    vendor_id: u32,
    self_type: u32,
    version: u64,
    unused: u64,
}

#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
struct SegmentInfo {
    offset: u64,
    size: u64,
    /// 1 for plain, 2 for compressed.
    compression: u64,
    /// 1 for encrypted, 2 for plain.
    encryption: u64,
}

#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
struct VersionInfo {
    unknown: [u32; 4],
}

#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
struct ControlHeader {
    control_type: u32,
    size: u32,
    /// 1 if another control follows.
    has_next: u32,
    unused: u32,
}

#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
struct DigestControl {
    header: ControlHeader,
    constant: [u8; 20],
    elf_digest: [u8; 32],
    unused: u32,
    lowest_firmware: u64,
}

#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
struct StoreControl {
    header: ControlHeader,
    unused: [u8; 0x100],
}

#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
struct MemoryControl {
    header: ControlHeader,
    is_used: u32,
    unused: [u8; 0xFC],
}

#[binrw::binwrite]
#[bw(little)]
#[repr(C)]
struct SharedSecretControl {
    header: ControlHeader,
    unused: [u8; 0x40],
}

pub fn create_eboot(velf: Velf) -> anyhow::Result<Vec<u8>> {
    let velf_bytes = velf::write_velf(&velf)?;

    let segment_infos = place_segments(&velf.segment_contents);
    let last_segment = &segment_infos[segment_infos.len() - 1];
    let self_file_size = last_segment.offset + last_segment.size;

    let headers = SelfHeaders {
        header: describe_self(
            velf.program_headers.len(),
            velf_bytes.len() as u64,
            self_file_size,
        ),
        app_info: AppInfo {
            permissions: NORMAL_APP_PERMISSIONS,
            vendor_id: 0,
            self_type: SELF_TYPE_APP,
            version: 0x1_0000_0000_0000,
            unused: 0,
        },
        elf_header: velf.header,
        program_headers: velf.program_headers,
        segment_infos,
        version_info: VersionInfo {
            unknown: [1, 0, 16, 0],
        },
        digest: DigestControl {
            header: ControlHeader::new(4, size_of::<DigestControl>() as u32, true),
            constant: DIGEST_CONSTANT,
            elf_digest: sha2::Sha256::digest(&velf_bytes).into(),
            unused: 0,
            lowest_firmware: 0,
        },
        store: StoreControl {
            header: ControlHeader::new(5, size_of::<StoreControl>() as u32, true),
            unused: [0; _],
        },
        memory: MemoryControl {
            header: ControlHeader::new(6, size_of::<MemoryControl>() as u32, true),
            is_used: 1,
            unused: [0; _],
        },
        shared_secret: SharedSecretControl {
            header: ControlHeader::new(7, size_of::<SharedSecretControl>() as u32, false),
            unused: [0; _],
        },
    };

    write_self(&headers, &velf.segment_contents)
}

/// Decides where in the SELF each segment goes, one after the other behind the headers.
fn place_segments(segment_contents: &[Vec<u8>]) -> Vec<SegmentInfo> {
    let mut offset = HEADERS_SIZE as usize;
    let mut segment_infos = Vec::new();
    for contents in segment_contents {
        segment_infos.push(SegmentInfo {
            offset: offset as u64,
            size: contents.len() as u64,
            compression: 1,
            encryption: 2,
        });
        offset = (offset + contents.len()).next_multiple_of(SEGMENT_ALIGNMENT);
    }

    segment_infos
}

fn describe_self(segment_count: usize, elf_file_size: u64, self_file_size: u64) -> SelfHeader {
    let segment_infos_offset =
        PROGRAM_HEADERS_OFFSET as usize + segment_count * size_of::<ProgramHeader>();
    let version_info_offset = segment_infos_offset + segment_count * size_of::<SegmentInfo>();
    let controls_offset = version_info_offset + size_of::<VersionInfo>();
    let controls_size = size_of::<DigestControl>()
        + size_of::<StoreControl>()
        + size_of::<MemoryControl>()
        + size_of::<SharedSecretControl>();

    SelfHeader {
        version: 3,
        sdk_type: 0xC0,
        header_type: 1,
        metadata_offset: 0x600,
        headers_size: HEADERS_SIZE.into(),
        elf_file_size,
        self_file_size,
        unknown: 0,
        self_offset: 4,
        app_info_offset: APP_INFO_OFFSET.into(),
        elf_header_offset: ELF_HEADER_OFFSET.into(),
        program_headers_offset: PROGRAM_HEADERS_OFFSET.into(),
        section_headers_offset: 0,
        segment_infos_offset: segment_infos_offset as u64,
        version_info_offset: version_info_offset as u64,
        controls_offset: controls_offset as u64,
        controls_size: controls_size as u64,
        unused: 0,
    }
}

impl ControlHeader {
    fn new(control_type: u32, size: u32, has_next: bool) -> Self {
        Self {
            control_type,
            size,
            has_next: has_next.into(),
            unused: 0,
        }
    }
}

fn write_self(headers: &SelfHeaders, segment_contents: &[Vec<u8>]) -> anyhow::Result<Vec<u8>> {
    let mut file = io::Cursor::new(Vec::new());

    headers.write(&mut file)?;
    anyhow::ensure!(
        file.position() <= HEADERS_SIZE.into(),
        "the program has too many segments"
    );

    for (segment_info, contents) in headers.segment_infos.iter().zip(segment_contents) {
        file.seek(io::SeekFrom::Start(segment_info.offset))?;
        file.write_all(contents)?;
    }

    Ok(file.into_inner())
}
