// Veneer — GPL-3.0-only.
// Adapted from VelocityRL `src-tauri/src/upk/compression.rs`
// (c) bits / bitsfdb and contributors, GPL-3.0. See third_party/velocityrl.
//
// Decompresses one zlib chunk of a package (UE3 chunk layout).

use flate2::read::ZlibDecoder;
use std::io::{self, Cursor, Read};
const PACKAGE_FILE_TAG: u32 = 0x9E2A83C1;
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
