//! Creates `param.sfo`, a table that tells the Vita the app's id and title.

use std::io;

use binrw::BinWrite as _;

use crate::build::app::App;

const FORMAT_VERSION: u32 = 0x101;
const HEADER_SIZE: usize = 20;
const ENTRY_SIZE: usize = 16;

const VALUE_TYPE_TEXT: u8 = 2;
const VALUE_TYPE_NUMBER: u8 = 4;

const TITLE_CAPACITY: usize = 128;
const SHORT_TITLE_CAPACITY: usize = 52;

enum Value<'app> {
    Number(u32),
    Text(&'app str),
    /// A text that always takes up this many bytes.
    TextWithCapacity(&'app str, usize),
}

#[binrw::binwrite]
#[bw(little, magic = b"\0PSF")]
struct Header {
    version: u32,
    keys_offset: u32,
    values_offset: u32,
    entry_count: u32,
}

#[binrw::binwrite]
#[bw(little)]
struct Entry {
    key_offset: u16,
    alignment: u8,
    value_type: u8,
    used_size: u32,
    full_size: u32,
    value_offset: u32,
}

pub fn create_sfo(app: &App) -> anyhow::Result<Vec<u8>> {
    anyhow::ensure!(
        app.title.len() < TITLE_CAPACITY,
        "title is longer than {} bytes",
        TITLE_CAPACITY - 1
    );
    let short_title = &app.title[..app.title.floor_char_boundary(SHORT_TITLE_CAPACITY - 1)];

    // The Vita expects the keys in alphabetical order.
    encode_table(&[
        ("APP_VER", Value::Text("01.00")),
        ("ATTRIBUTE", Value::Number(0x8000)),
        ("ATTRIBUTE2", Value::Number(0)),
        ("ATTRIBUTE_MINOR", Value::Number(0x10)),
        ("BOOT_FILE", Value::TextWithCapacity("", 32)),
        ("CATEGORY", Value::Text("gd")),
        ("CONTENT_ID", Value::TextWithCapacity("", 48)),
        ("EBOOT_APP_MEMSIZE", Value::Number(0)),
        ("EBOOT_ATTRIBUTE", Value::Number(0)),
        ("EBOOT_PHY_MEMSIZE", Value::Number(0)),
        ("LAREA_TYPE", Value::Number(0)),
        ("NP_COMMUNICATION_ID", Value::TextWithCapacity("", 16)),
        ("PARENTAL_LEVEL", Value::Number(0)),
        ("PSP2_DISP_VER", Value::Text("00.000")),
        ("PSP2_SYSTEM_VER", Value::Number(0)),
        (
            "STITLE",
            Value::TextWithCapacity(short_title, SHORT_TITLE_CAPACITY),
        ),
        ("TITLE", Value::TextWithCapacity(&app.title, TITLE_CAPACITY)),
        ("TITLE_ID", Value::Text(&app.title_id)),
        ("VERSION", Value::Text("01.00")),
    ])
}

/// The file has four parts: the header, an entry for each value, all keys and all values.
fn encode_table(table: &[(&str, Value)]) -> anyhow::Result<Vec<u8>> {
    let mut entries = Vec::new();
    let mut keys = Vec::new();
    let mut values = Vec::new();

    for (key, value) in table {
        let (value_type, mut value_bytes, capacity) = match value {
            Value::Number(number) => (VALUE_TYPE_NUMBER, number.to_le_bytes().to_vec(), 4),
            Value::Text(text) => (VALUE_TYPE_TEXT, zero_terminated(text), 0),
            Value::TextWithCapacity(text, capacity) => {
                (VALUE_TYPE_TEXT, zero_terminated(text), *capacity)
            }
        };
        let used_size = value_bytes.len();
        value_bytes.resize(used_size.max(capacity).next_multiple_of(4), 0);

        entries.push(Entry {
            key_offset: keys.len() as u16,
            alignment: 4,
            value_type,
            used_size: used_size as u32,
            full_size: value_bytes.len() as u32,
            value_offset: values.len() as u32,
        });
        keys.extend(zero_terminated(key));
        values.extend(value_bytes);
    }
    keys.resize(keys.len().next_multiple_of(4), 0);

    let keys_offset = HEADER_SIZE + entries.len() * ENTRY_SIZE;
    let header = Header {
        version: FORMAT_VERSION,
        keys_offset: keys_offset as u32,
        values_offset: (keys_offset + keys.len()) as u32,
        entry_count: entries.len() as u32,
    };

    let mut file = io::Cursor::new(Vec::new());
    header.write(&mut file)?;
    entries.write_le(&mut file)?;
    keys.write_le(&mut file)?;
    values.write_le(&mut file)?;

    Ok(file.into_inner())
}

fn zero_terminated(text: &str) -> Vec<u8> {
    [text.as_bytes(), &[0]].concat()
}
