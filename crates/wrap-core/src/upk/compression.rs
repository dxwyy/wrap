// Wrap — GPL-3.0-only.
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

    // Sizes come from the file: a damaged one must not ask for gigabytes.
    let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m.to_string());
    let total = usize::try_from(total_uncomp).ok().filter(|&n| n <= super::package::MAX_UNPACKED).ok_or_else(|| bad("chunk too large"))?;
    let mut out = Vec::with_capacity(total.min(payload.len().saturating_mul(1100)));
    for (comp_size, uncomp_size) in &blocks {
        let (Ok(comp_size), Ok(uncomp_size)) = (usize::try_from(*comp_size), u64::try_from(*uncomp_size)) else { return Err(bad("negative block size")) };
        let start = c.position() as usize;
        let end = start + comp_size;
        if end > payload.len() {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "block data overrun"));
        }
        let block_data = &payload[start..end];
        let mut decoder = ZlibDecoder::new(block_data).take(uncomp_size);
        let mut block_out = Vec::new();
        decoder.read_to_end(&mut block_out)?;
        out.extend_from_slice(&block_out);
        c.set_position(end as u64);
    }
    Ok(out)
}

/// Compresses data, given in pieces, into one chunk: header, block sizes,
/// then zlib blocks of 128 KiB each, the layout the game reads.
pub fn compress_chunk(pieces: &[&[u8]]) -> io::Result<Vec<u8>> {
    let len: usize = pieces.iter().map(|p| p.len()).sum();
    // Pieces cut where the blocks end, so that each block can be packed alone.
    let mut parts: Vec<Vec<&[u8]>> = vec![Vec::new(); len.div_ceil(BLOCK_SIZE)];
    let mut at = 0;
    for mut piece in pieces.iter().copied() {
        while !piece.is_empty() {
            let (now, later) = piece.split_at(piece.len().min(BLOCK_SIZE - at % BLOCK_SIZE));
            parts[at / BLOCK_SIZE].push(now);
            at += now.len();
            piece = later;
        }
    }
    let pack = |part: &Vec<&[u8]>| -> io::Result<(Vec<u8>, usize)> {
        let part = part.concat();
        // The best level is up to 3 times slower, for files 0.1 % smaller.
        let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
        enc.write_all(&part)?;
        Ok((enc.finish()?, part.len()))
    };
    // Packing is nearly all the work of a swap: every core takes its share.
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let share = parts.len().div_ceil(cores).max(1);
    let done: Vec<io::Result<Vec<_>>> = std::thread::scope(|s| {
        let jobs: Vec<_> = parts.chunks(share).map(|some| s.spawn(move || some.iter().map(pack).collect())).collect();
        jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| Err(io::Error::other("packing failed")))).collect()
    });
    let mut blocks = Vec::with_capacity(parts.len());
    for some in done {
        blocks.extend(some?);
    }
    let total: usize = blocks.iter().map(|(b, _)| b.len()).sum();
    let mut out = Vec::with_capacity(16 + blocks.len() * 8 + total);
    for v in [PACKAGE_FILE_TAG as i32, BLOCK_SIZE as i32, total as i32, len as i32] {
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
