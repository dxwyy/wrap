// Veneer — GPL-3.0-only.
// Adapted from VelocityRL `src-tauri/src/upk/compression.rs`
// (c) bits / bitsfdb and contributors, GPL-3.0. See third_party/velocityrl.
//
// Decompresses and compresses one zlib chunk of a package (UE3 chunk layout).

use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use std::io::{self, Cursor, Read, Write};
const PACKAGE_FILE_TAG: u32 = 0x9E2A83C1;
const BLOCK_SIZE: usize = 0x20000;
use super::parser::read_i32;

pub fn decompress_chunk(payload: &[u8]) -> io::Result<Vec<u8>> {
    let mut c = Cursor::new(payload);

    let tag = {
        let mut b = [0u8; 4];
        c.read_exact(&mut b)?;
        u32::from_le_bytes(b)
    };
    if tag != PACKAGE_FILE_TAG {
        return Err(io::Error::new(io::ErrorKind::InvalidData,
            format!("bad chunk magic: 0x{:08X}", tag)));
    }
    let _block_size = read_i32(&mut c)?;
    let _total_comp = read_i32(&mut c)?;
    let total_uncomp = read_i32(&mut c)?;

    let mut blocks: Vec<(i32, i32)> = Vec::new();
    let mut sum_uncomp = 0i32;
    while sum_uncomp < total_uncomp {
        let comp = read_i32(&mut c)?;
        let uncomp = read_i32(&mut c)?;
        blocks.push((comp, uncomp));
        sum_uncomp = sum_uncomp.saturating_add(uncomp);
    }

    let mut out = Vec::with_capacity(total_uncomp as usize);
    for (comp_size, _uncomp_size) in &blocks {
        let start = c.position() as usize;
        let end = start + *comp_size as usize;
        if end > payload.len() {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "block data overrun"));
        }
        let block_data = &payload[start..end];
        let mut decoder = ZlibDecoder::new(block_data);
        let mut block_out = Vec::new();
        decoder.read_to_end(&mut block_out)?;
        out.extend_from_slice(&block_out);
        c.set_position(end as u64);
    }
    Ok(out)
}

/// Compresses data into one chunk: header, block sizes, then zlib blocks of
/// 128 KiB each, the layout the game reads.
pub fn compress_chunk(data: &[u8]) -> io::Result<Vec<u8>> {
    let mut blocks = Vec::new();
    for part in data.chunks(BLOCK_SIZE) {
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
        enc.write_all(part)?;
        blocks.push((enc.finish()?, part.len()));
    }
    let total: usize = blocks.iter().map(|(b, _)| b.len()).sum();
    let mut out = Vec::with_capacity(16 + blocks.len() * 8 + total);
    for v in [PACKAGE_FILE_TAG as i32, BLOCK_SIZE as i32, total as i32, data.len() as i32] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for (b, n) in &blocks {
        out.extend_from_slice(&(b.len() as i32).to_le_bytes());
        out.extend_from_slice(&(*n as i32).to_le_bytes());
    }
    for (b, _) in &blocks {
        out.extend_from_slice(b);
    }
    Ok(out)
}
