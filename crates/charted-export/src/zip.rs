//! Minimal ZIP writer: fixed timestamps (deterministic output), UTF-8 names,
//! Deflate when it makes the entry smaller, otherwise stored.

use crate::ExportError;
use miniz_oxide::deflate::compress_to_vec;

pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *slot = c;
        }
        t
    });
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = table[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

struct Entry {
    name: String,
    crc: u32,
    method: u16,
    csize: u32,
    usize: u32,
    offset: u32,
}

#[derive(Default)]
pub struct ZipWriter {
    buf: Vec<u8>,
    entries: Vec<Entry>,
}

fn p16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_le_bytes());
}
fn p32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_le_bytes());
}

const DOS_DATE_1980_01_01: u16 = 0x0021;

impl ZipWriter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, name: &str, data: &[u8]) -> Result<(), ExportError> {
        if self.entries.len() >= u16::MAX as usize
            || data.len() > u32::MAX as usize / 2
            || self.buf.len() > u32::MAX as usize / 2
        {
            return Err(ExportError::TooLarge);
        }
        let crc = crc32(data);
        let deflated = compress_to_vec(data, 6);
        let (method, body): (u16, &[u8]) = if deflated.len() < data.len() {
            (8, &deflated)
        } else {
            (0, data)
        };
        let offset = self.buf.len() as u32;
        let b = &mut self.buf;
        p32(b, 0x0403_4b50);
        p16(b, 20);
        p16(b, 0x0800); // UTF-8 names
        p16(b, method);
        p16(b, 0); // time
        p16(b, DOS_DATE_1980_01_01);
        p32(b, crc);
        p32(b, body.len() as u32);
        p32(b, data.len() as u32);
        p16(b, name.len() as u16);
        p16(b, 0);
        b.extend_from_slice(name.as_bytes());
        b.extend_from_slice(body);
        self.entries.push(Entry {
            name: name.to_string(),
            crc,
            method,
            csize: body.len() as u32,
            usize: data.len() as u32,
            offset,
        });
        Ok(())
    }

    pub fn finish(mut self) -> Result<Vec<u8>, ExportError> {
        let cd_start = self.buf.len() as u32;
        let b = &mut self.buf;
        for e in &self.entries {
            p32(b, 0x0201_4b50);
            p16(b, 20);
            p16(b, 20);
            p16(b, 0x0800);
            p16(b, e.method);
            p16(b, 0);
            p16(b, DOS_DATE_1980_01_01);
            p32(b, e.crc);
            p32(b, e.csize);
            p32(b, e.usize);
            p16(b, e.name.len() as u16);
            p16(b, 0);
            p16(b, 0);
            p16(b, 0);
            p16(b, 0);
            p32(b, 0);
            p32(b, e.offset);
            b.extend_from_slice(e.name.as_bytes());
        }
        let cd_size = b.len() as u32 - cd_start;
        p32(b, 0x0605_4b50);
        p16(b, 0);
        p16(b, 0);
        p16(b, self.entries.len() as u16);
        p16(b, self.entries.len() as u16);
        p32(b, cd_size);
        p32(b, cd_start);
        p16(b, 0);
        Ok(self.buf)
    }
}
