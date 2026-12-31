//! Zero-dependency pure-Rust update package extractor & verifier for CopyBox self-update.
//!
//! Supports:
//! - PKZIP archives containing `CopyBox.exe` (and optional `使用说明.txt`) using Method 0 (Store)
//!   or Method 8 (RFC 1951 Raw Deflate: Stored, Fixed Huffman, and Dynamic Huffman blocks).
//! - IEEE CRC-32 validation + strict per-entry and total decompression caps (ZIP-bomb safe).
//! - Optional SHA-256 verification against GitHub Release API `digest` (`sha256:<hex>`).
//! - Windows PE header & CPU architecture verification (x64 `0x8664` vs x86 `0x014C`, non-DLL).

use std::fmt;

use sha2::{Digest, Sha256};

pub const MAX_UPDATE_DOWNLOAD_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_UPDATE_EXE_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_UPDATE_README_BYTES: usize = 512 * 1024;

const PE_MACHINE_I386: u16 = 0x014C;
const PE_MACHINE_AMD64: u16 = 0x8664;
const IMAGE_FILE_EXECUTABLE_IMAGE: u16 = 0x0002;
const IMAGE_FILE_DLL: u16 = 0x2000;

#[derive(Debug, Clone)]
pub struct ExtractedUpdatePayload {
    pub exe_bytes: Vec<u8>,
    pub readme_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdatePackageError {
    Sha256Mismatch,
    CorruptArchive(String),
    MissingExecutable,
    InvalidPeHeader,
    ArchMismatch {
        expect_32bit: bool,
        found_machine: u16,
    },
    PayloadTooLarge,
}

impl fmt::Display for UpdatePackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Sha256Mismatch => write!(f, "SHA-256 checksum mismatch"),
            Self::CorruptArchive(msg) => write!(f, "corrupt archive: {msg}"),
            Self::MissingExecutable => write!(f, "CopyBox.exe not found in archive"),
            Self::InvalidPeHeader => write!(f, "invalid Windows PE executable header"),
            Self::ArchMismatch {
                expect_32bit,
                found_machine,
            } => write!(
                f,
                "architecture mismatch (expect_32bit={expect_32bit}, machine=0x{found_machine:04X})"
            ),
            Self::PayloadTooLarge => write!(f, "update payload exceeds safety limit"),
        }
    }
}

impl std::error::Error for UpdatePackageError {}

// ============================================================================
// IEEE CRC-32
// ============================================================================

const fn build_crc32_table() -> [u32; 256] {
    let mut tbl = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut c = i as u32;
        let mut j = 0;
        while j < 8 {
            let mask = (c & 1).wrapping_neg();
            c = (c >> 1) ^ (0xEDB8_8320 & mask);
            j += 1;
        }
        tbl[i] = c;
        i += 1;
    }
    tbl
}

const CRC32_TABLE: [u32; 256] = build_crc32_table();

pub fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc = CRC32_TABLE[((crc ^ b as u32) & 0xFF) as usize] ^ (crc >> 8);
    }
    !crc
}

// ============================================================================
// Pure-Rust RFC 1951 Raw Deflate Decompressor (Stored / Fixed / Dynamic)
// ============================================================================

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const CL_ORDER: [usize; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];
const MAX_HUFF_BITS: usize = 15;
const FAST_LUT_BITS: usize = 9;
const FAST_LUT_SIZE: usize = 1 << FAST_LUT_BITS;

struct BitReader<'a> {
    src: &'a [u8],
    pos: usize,
    bit_buf: u64,
    bit_cnt: u32,
}

impl<'a> BitReader<'a> {
    fn new(src: &'a [u8]) -> Self {
        Self {
            src,
            pos: 0,
            bit_buf: 0,
            bit_cnt: 0,
        }
    }

    #[inline]
    fn fill_bits(&mut self) {
        while self.bit_cnt <= 56 {
            if let Some(&b) = self.src.get(self.pos) {
                self.pos += 1;
                self.bit_buf |= (b as u64) << self.bit_cnt;
                self.bit_cnt += 8;
            } else {
                break;
            }
        }
    }

    #[inline]
    fn consume_bits(&mut self, n: u32) {
        self.bit_buf >>= n;
        self.bit_cnt -= n;
    }

    #[inline]
    fn ensure_bits(&mut self, n: u32) -> Result<(), String> {
        while self.bit_cnt < n {
            let Some(&b) = self.src.get(self.pos) else {
                return Err("unexpected end of deflate stream".to_string());
            };
            self.pos += 1;
            self.bit_buf |= (b as u64) << self.bit_cnt;
            self.bit_cnt += 8;
        }
        Ok(())
    }

    #[inline]
    fn read_bits(&mut self, n: u32) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        self.ensure_bits(n)?;
        let val = (self.bit_buf & ((1u64 << n) - 1)) as u32;
        self.consume_bits(n);
        Ok(val)
    }

    #[inline]
    fn read_bit(&mut self) -> Result<u32, String> {
        if self.bit_cnt == 0 {
            self.ensure_bits(1)?;
        }
        let bit = (self.bit_buf & 1) as u32;
        self.consume_bits(1);
        Ok(bit)
    }

    fn align_to_byte(&mut self) {
        let drop_bits = self.bit_cnt & 7;
        self.bit_buf >>= drop_bits;
        self.bit_cnt -= drop_bits;
    }

    fn read_aligned_bytes(&mut self, len: usize) -> Result<&'a [u8], String> {
        // Drain any whole buffered bytes first so pos reflects exact unread byte index.
        let buffered_bytes = (self.bit_cnt / 8) as usize;
        if buffered_bytes > 0 {
            self.pos = self.pos.saturating_sub(buffered_bytes);
            self.bit_buf = 0;
            self.bit_cnt = 0;
        }
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| "stored block length overflow".to_string())?;
        let slice = self
            .src
            .get(self.pos..end)
            .ok_or_else(|| "truncated stored deflate block".to_string())?;
        self.pos = end;
        Ok(slice)
    }
}

#[inline]
fn reverse_bits(code: u32, len: usize) -> usize {
    let mut v = code;
    let mut rev = 0usize;
    for _ in 0..len {
        rev = (rev << 1) | (v & 1) as usize;
        v >>= 1;
    }
    rev
}

struct HuffmanTable {
    counts: [u16; MAX_HUFF_BITS + 1],
    symbols: Vec<u16>,
    max_len: usize,
    /// O(1) 9-bit lookup table: low 16 bits = symbol, high 16 bits = code length (1..=9), 0 = slow path.
    fast_lut: [u32; FAST_LUT_SIZE],
}

impl HuffmanTable {
    fn from_code_lengths(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; MAX_HUFF_BITS + 1];
        let mut max_len = 0usize;
        for &l in lengths {
            let lu = l as usize;
            if lu > MAX_HUFF_BITS {
                return Err("huffman code length exceeds 15 bits".to_string());
            }
            if lu > 0 {
                counts[lu] = counts[lu]
                    .checked_add(1)
                    .ok_or_else(|| "huffman symbol count overflow".to_string())?;
                if lu > max_len {
                    max_len = lu;
                }
            }
        }
        if max_len == 0 {
            // Empty distance table is permitted by RFC 1951 when a block uses literals only.
            return Ok(Self {
                counts,
                symbols: Vec::new(),
                max_len: 0,
                fast_lut: [0u32; FAST_LUT_SIZE],
            });
        }

        // Check for oversubscribed Huffman tree.
        let mut left: i32 = 1;
        for len in 1..=max_len {
            left <<= 1;
            left -= counts[len] as i32;
            if left < 0 {
                return Err("oversubscribed huffman code table".to_string());
            }
        }

        let mut offsets = [0usize; MAX_HUFF_BITS + 1];
        let mut total = 0usize;
        for len in 1..=max_len {
            offsets[len] = total;
            total += counts[len] as usize;
        }
        let mut symbols = vec![0u16; total];
        for (sym, &l) in lengths.iter().enumerate() {
            let lu = l as usize;
            if lu > 0 {
                symbols[offsets[lu]] = sym as u16;
                offsets[lu] += 1;
            }
        }

        // Populate 9-bit fast lookup table for canonical lengths 1..=9.
        let mut fast_lut = [0u32; FAST_LUT_SIZE];
        let mut code: u32 = 0;
        let mut sym_idx: usize = 0;
        for len in 1..=max_len.min(FAST_LUT_BITS) {
            let count = counts[len] as usize;
            let step = 1usize << len;
            for i in 0..count {
                let sym = symbols[sym_idx + i] as u32;
                let entry = ((len as u32) << 16) | sym;
                let mut slot = reverse_bits(code, len);
                while slot < FAST_LUT_SIZE {
                    fast_lut[slot] = entry;
                    slot += step;
                }
                code += 1;
            }
            sym_idx += count;
            code <<= 1;
        }

        Ok(Self {
            counts,
            symbols,
            max_len,
            fast_lut,
        })
    }

    #[inline]
    fn decode(&self, br: &mut BitReader<'_>) -> Result<u16, String> {
        if self.max_len == 0 {
            return Err("decode attempted on empty huffman table".to_string());
        }
        br.fill_bits();
        let entry = self.fast_lut[(br.bit_buf & ((FAST_LUT_SIZE as u64) - 1)) as usize];
        if entry != 0 {
            let len = entry >> 16;
            if len <= br.bit_cnt {
                br.consume_bits(len);
                return Ok((entry & 0xFFFF) as u16);
            }
            return Err("unexpected end of deflate stream".to_string());
        }
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: usize = 0;
        for len in 1..=self.max_len {
            code |= br.read_bit()? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[index + (code - first) as usize]);
            }
            index += count as usize;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err("invalid huffman code in deflate stream".to_string())
    }
}

fn fixed_huffman_tables() -> (HuffmanTable, HuffmanTable) {
    let mut lit_len = [0u8; 288];
    lit_len[..144].fill(8);
    lit_len[144..256].fill(9);
    lit_len[256..280].fill(7);
    lit_len[280..288].fill(8);
    let dist = [5u8; 32];
    (
        HuffmanTable::from_code_lengths(&lit_len).expect("valid fixed litlen"),
        HuffmanTable::from_code_lengths(&dist).expect("valid fixed dist"),
    )
}

fn read_dynamic_huffman_tables(
    br: &mut BitReader<'_>,
) -> Result<(HuffmanTable, HuffmanTable), String> {
    let hlit = br.read_bits(5)? as usize + 257;
    let hdist = br.read_bits(5)? as usize + 1;
    let hclen = br.read_bits(4)? as usize + 4;
    if hlit > 286 || hdist > 30 || hclen > 19 {
        return Err("invalid dynamic huffman header counts".to_string());
    }

    let mut cl_lengths = [0u8; 19];
    for &idx in CL_ORDER.iter().take(hclen) {
        cl_lengths[idx] = br.read_bits(3)? as u8;
    }
    let cl_table = HuffmanTable::from_code_lengths(&cl_lengths)?;

    let total_codes = hlit + hdist;
    let mut lengths = Vec::with_capacity(total_codes);
    while lengths.len() < total_codes {
        let sym = cl_table.decode(br)?;
        match sym {
            0..=15 => lengths.push(sym as u8),
            16 => {
                let Some(&prev) = lengths.last() else {
                    return Err("repeat code 16 at start of code lengths".to_string());
                };
                let rep = br.read_bits(2)? as usize + 3;
                if lengths.len() + rep > total_codes {
                    return Err("repeat code 16 overflows code length table".to_string());
                }
                lengths.resize(lengths.len() + rep, prev);
            }
            17 => {
                let rep = br.read_bits(3)? as usize + 3;
                if lengths.len() + rep > total_codes {
                    return Err("repeat code 17 overflows code length table".to_string());
                }
                lengths.resize(lengths.len() + rep, 0);
            }
            18 => {
                let rep = br.read_bits(7)? as usize + 11;
                if lengths.len() + rep > total_codes {
                    return Err("repeat code 18 overflows code length table".to_string());
                }
                lengths.resize(lengths.len() + rep, 0);
            }
            _ => return Err("invalid code length symbol".to_string()),
        }
    }

    if lengths.get(256).copied().unwrap_or(0) == 0 {
        return Err("missing end-of-block symbol in dynamic huffman table".to_string());
    }
    let lit_table = HuffmanTable::from_code_lengths(&lengths[..hlit])?;
    let dist_table = HuffmanTable::from_code_lengths(&lengths[hlit..])?;
    Ok((lit_table, dist_table))
}

fn decode_huffman_block(
    br: &mut BitReader<'_>,
    lit_table: &HuffmanTable,
    dist_table: &HuffmanTable,
    out: &mut Vec<u8>,
    max_out: usize,
) -> Result<(), String> {
    loop {
        let sym = lit_table.decode(br)?;
        if sym < 256 {
            if out.len() >= max_out {
                return Err("decompressed output exceeds safety cap".to_string());
            }
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let len_idx = (sym - 257) as usize;
            if len_idx >= LEN_BASE.len() {
                return Err("invalid deflate length symbol".to_string());
            }
            let extra = br.read_bits(LEN_EXTRA[len_idx] as u32)? as usize;
            let match_len = LEN_BASE[len_idx] as usize + extra;

            let dist_sym = dist_table.decode(br)? as usize;
            if dist_sym >= DIST_BASE.len() {
                return Err("invalid deflate distance symbol".to_string());
            }
            let d_extra = br.read_bits(DIST_EXTRA[dist_sym] as u32)? as usize;
            let distance = DIST_BASE[dist_sym] as usize + d_extra;

            if distance == 0 || distance > out.len() {
                return Err("deflate back-reference exceeds output buffer".to_string());
            }
            if out.len().saturating_add(match_len) > max_out {
                return Err("decompressed output exceeds safety cap".to_string());
            }
            // Byte-by-byte copy handles overlapping LZ77 runs cleanly (e.g. distance < match_len).
            for _ in 0..match_len {
                let b = out[out.len() - distance];
                out.push(b);
            }
        }
    }
}

/// Pure-Rust RFC 1951 raw Deflate decompressor enforcing a hard `max_out` cap against ZIP bombs.
pub fn inflate_raw_deflate(src: &[u8], max_out: usize) -> Result<Vec<u8>, String> {
    let mut br = BitReader::new(src);
    let mut out = Vec::with_capacity(src.len().saturating_mul(2).min(max_out).min(256 * 1024));
    let mut fixed_cache: Option<(HuffmanTable, HuffmanTable)> = None;

    loop {
        let bfinal = br.read_bit()?;
        let btype = br.read_bits(2)?;
        match btype {
            0 => {
                br.align_to_byte();
                let hdr = br.read_aligned_bytes(4)?;
                let len = u16::from_le_bytes([hdr[0], hdr[1]]) as usize;
                let nlen = u16::from_le_bytes([hdr[2], hdr[3]]) as usize;
                if len != (!nlen & 0xFFFF) {
                    return Err("corrupt stored deflate block length check".to_string());
                }
                if out.len().saturating_add(len) > max_out {
                    return Err("decompressed output exceeds safety cap".to_string());
                }
                let raw = br.read_aligned_bytes(len)?;
                out.extend_from_slice(raw);
            }
            1 => {
                let (lt, dt) = fixed_cache.get_or_insert_with(fixed_huffman_tables);
                decode_huffman_block(&mut br, lt, dt, &mut out, max_out)?;
            }
            2 => {
                let (lt, dt) = read_dynamic_huffman_tables(&mut br)?;
                decode_huffman_block(&mut br, &lt, &dt, &mut out, max_out)?;
            }
            _ => return Err("reserved deflate block type 3".to_string()),
        }
        if bfinal != 0 {
            break;
        }
    }

    Ok(out)
}

// ============================================================================
// PKZIP Reader & PE / SHA-256 Verifiers
// ============================================================================

#[inline]
fn read_u16(b: &[u8], off: usize) -> Option<u16> {
    let s = b.get(off..off.checked_add(2)?)?;
    Some(u16::from_le_bytes([s[0], s[1]]))
}

#[inline]
fn read_u32(b: &[u8], off: usize) -> Option<u32> {
    let s = b.get(off..off.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn is_safe_archive_path(name: &str) -> bool {
    if name.is_empty() || name.starts_with('/') || name.starts_with('\\') || name.contains(':') {
        return false;
    }
    if name.contains('\0') {
        return false;
    }
    for seg in name.split(['/', '\\']) {
        if seg == ".." {
            return false;
        }
    }
    true
}

fn archive_basename(name: &str) -> &str {
    name.rsplit(['/', '\\']).next().unwrap_or(name)
}

fn extract_zip_entry(
    zip: &[u8],
    local_off: usize,
    method: u16,
    comp_size: usize,
    uncomp_size: usize,
    expected_crc: u32,
    max_out: usize,
) -> Result<Vec<u8>, UpdatePackageError> {
    if uncomp_size > max_out {
        return Err(UpdatePackageError::PayloadTooLarge);
    }
    let sig = read_u32(zip, local_off)
        .ok_or_else(|| UpdatePackageError::CorruptArchive("bad local header offset".to_string()))?;
    if sig != 0x0403_4B50 {
        return Err(UpdatePackageError::CorruptArchive(
            "invalid local file header signature".to_string(),
        ));
    }
    let name_len = read_u16(zip, local_off + 26)
        .ok_or_else(|| UpdatePackageError::CorruptArchive("truncated local header".to_string()))?
        as usize;
    let extra_len = read_u16(zip, local_off + 28)
        .ok_or_else(|| UpdatePackageError::CorruptArchive("truncated local header".to_string()))?
        as usize;
    let data_start = local_off
        .checked_add(30)
        .and_then(|v| v.checked_add(name_len))
        .and_then(|v| v.checked_add(extra_len))
        .ok_or_else(|| UpdatePackageError::CorruptArchive("local data offset overflow".to_string()))?;
    let data_end = data_start
        .checked_add(comp_size)
        .ok_or_else(|| UpdatePackageError::CorruptArchive("local data size overflow".to_string()))?;
    let comp_slice = zip
        .get(data_start..data_end)
        .ok_or_else(|| UpdatePackageError::CorruptArchive("truncated entry payload".to_string()))?;

    let out = match method {
        0 => {
            if comp_slice.len() > max_out {
                return Err(UpdatePackageError::PayloadTooLarge);
            }
            comp_slice.to_vec()
        }
        8 => inflate_raw_deflate(comp_slice, max_out)
            .map_err(UpdatePackageError::CorruptArchive)?,
        other => {
            return Err(UpdatePackageError::CorruptArchive(format!(
                "unsupported zip compression method {other}"
            )));
        }
    };

    if out.len() != uncomp_size {
        return Err(UpdatePackageError::CorruptArchive(
            "uncompressed size mismatch".to_string(),
        ));
    }
    if crc32_ieee(&out) != expected_crc {
        return Err(UpdatePackageError::CorruptArchive(
            "CRC-32 checksum mismatch".to_string(),
        ));
    }
    Ok(out)
}

fn find_eocd_offset(zip: &[u8]) -> Option<usize> {
    if zip.len() < 22 {
        return None;
    }
    let min_off = zip.len().saturating_sub(65_535 + 22);
    let mut i = zip.len() - 22;
    loop {
        if zip[i..i + 4] == [0x50, 0x4B, 0x05, 0x06] {
            let comment_len = read_u16(zip, i + 20)? as usize;
            if i + 22 + comment_len == zip.len() {
                return Some(i);
            }
        }
        if i <= min_off {
            break;
        }
        i -= 1;
    }
    None
}

fn extract_from_zip(zip: &[u8]) -> Result<ExtractedUpdatePayload, UpdatePackageError> {
    let eocd_off = find_eocd_offset(zip).ok_or_else(|| {
        UpdatePackageError::CorruptArchive("missing end-of-central-directory record".to_string())
    })?;
    let total_entries = read_u16(zip, eocd_off + 10)
        .ok_or_else(|| UpdatePackageError::CorruptArchive("truncated EOCD".to_string()))?
        as usize;
    let cd_size = read_u32(zip, eocd_off + 12)
        .ok_or_else(|| UpdatePackageError::CorruptArchive("truncated EOCD".to_string()))?
        as usize;
    let cd_offset = read_u32(zip, eocd_off + 16)
        .ok_or_else(|| UpdatePackageError::CorruptArchive("truncated EOCD".to_string()))?
        as usize;
    if cd_offset == 0xFFFF_FFFF || total_entries == 0xFFFF {
        return Err(UpdatePackageError::CorruptArchive(
            "ZIP64 archives are not supported".to_string(),
        ));
    }
    let cd_end = cd_offset
        .checked_add(cd_size)
        .ok_or_else(|| UpdatePackageError::CorruptArchive("central directory overflow".to_string()))?;
    if cd_end > eocd_off {
        return Err(UpdatePackageError::CorruptArchive(
            "central directory extends past EOCD".to_string(),
        ));
    }

    let mut exe_bytes: Option<Vec<u8>> = None;
    let mut readme_bytes: Option<Vec<u8>> = None;
    let mut cursor = cd_offset;
    for _ in 0..total_entries {
        let sig = read_u32(zip, cursor).ok_or_else(|| {
            UpdatePackageError::CorruptArchive("truncated central directory entry".to_string())
        })?;
        if sig != 0x0201_4B50 {
            return Err(UpdatePackageError::CorruptArchive(
                "invalid central directory signature".to_string(),
            ));
        }
        let method = read_u16(zip, cursor + 10).ok_or_else(|| {
            UpdatePackageError::CorruptArchive("truncated central directory header".to_string())
        })?;
        let crc = read_u32(zip, cursor + 16).ok_or_else(|| {
            UpdatePackageError::CorruptArchive("truncated central directory header".to_string())
        })?;
        let comp_size = read_u32(zip, cursor + 20).ok_or_else(|| {
            UpdatePackageError::CorruptArchive("truncated central directory header".to_string())
        })? as usize;
        let uncomp_size = read_u32(zip, cursor + 24).ok_or_else(|| {
            UpdatePackageError::CorruptArchive("truncated central directory header".to_string())
        })? as usize;
        let name_len = read_u16(zip, cursor + 28).ok_or_else(|| {
            UpdatePackageError::CorruptArchive("truncated central directory header".to_string())
        })? as usize;
        let extra_len = read_u16(zip, cursor + 30).ok_or_else(|| {
            UpdatePackageError::CorruptArchive("truncated central directory header".to_string())
        })? as usize;
        let comment_len = read_u16(zip, cursor + 32).ok_or_else(|| {
            UpdatePackageError::CorruptArchive("truncated central directory header".to_string())
        })? as usize;
        let local_off = read_u32(zip, cursor + 42).ok_or_else(|| {
            UpdatePackageError::CorruptArchive("truncated central directory header".to_string())
        })? as usize;
        let name_start = cursor + 46;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or_else(|| UpdatePackageError::CorruptArchive("entry name overflow".to_string()))?;
        let raw_name = zip.get(name_start..name_end).ok_or_else(|| {
            UpdatePackageError::CorruptArchive("truncated entry name".to_string())
        })?;
        let entry_name = String::from_utf8_lossy(raw_name);
        cursor = name_end
            .checked_add(extra_len)
            .and_then(|v| v.checked_add(comment_len))
            .ok_or_else(|| UpdatePackageError::CorruptArchive("central directory step overflow".to_string()))?;
        if cursor > cd_end {
            return Err(UpdatePackageError::CorruptArchive(
                "central directory entry exceeds directory bounds".to_string(),
            ));
        }

        if !is_safe_archive_path(&entry_name) || entry_name.ends_with(['/', '\\']) {
            continue;
        }
        let base = archive_basename(&entry_name);
        if exe_bytes.is_none() && base.eq_ignore_ascii_case("CopyBox.exe") {
            exe_bytes = Some(extract_zip_entry(
                zip,
                local_off,
                method,
                comp_size,
                uncomp_size,
                crc,
                MAX_UPDATE_EXE_BYTES,
            )?);
        } else if readme_bytes.is_none() && base == "使用说明.txt" {
            // Optional release notes file; ignore errors so a bad readme never blocks the exe update.
            readme_bytes = extract_zip_entry(
                zip,
                local_off,
                method,
                comp_size,
                uncomp_size,
                crc,
                MAX_UPDATE_README_BYTES,
            )
            .ok();
        }
    }

    let Some(exe) = exe_bytes else {
        return Err(UpdatePackageError::MissingExecutable);
    };
    Ok(ExtractedUpdatePayload {
        exe_bytes: exe,
        readme_bytes,
    })
}

/// Verifies raw downloaded bytes against an optional lowercase/uppercase 64-hex SHA-256 digest.
pub fn verify_optional_sha256(
    raw: &[u8],
    expected_hex: Option<&str>,
) -> Result<(), UpdatePackageError> {
    let Some(exp) = expected_hex.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(());
    };
    let mut hasher = Sha256::new();
    hasher.update(raw);
    let actual = hex::encode(hasher.finalize());
    if actual.eq_ignore_ascii_case(exp) {
        Ok(())
    } else {
        Err(UpdatePackageError::Sha256Mismatch)
    }
}

/// Validates that `exe_bytes` is a genuine Windows executable PE binary matching target arch.
pub fn validate_pe_binary(exe_bytes: &[u8], expect_32bit: bool) -> Result<(), UpdatePackageError> {
    if exe_bytes.len() < 1024 {
        return Err(UpdatePackageError::InvalidPeHeader);
    }
    if &exe_bytes[0..2] != b"MZ" {
        return Err(UpdatePackageError::InvalidPeHeader);
    }
    let e_lfanew = read_u32(exe_bytes, 0x3C).ok_or(UpdatePackageError::InvalidPeHeader)? as usize;
    let pe_sig = read_u32(exe_bytes, e_lfanew).ok_or(UpdatePackageError::InvalidPeHeader)?;
    if pe_sig != 0x0000_4550 {
        return Err(UpdatePackageError::InvalidPeHeader);
    }
    let coff_off = e_lfanew + 4;
    let machine = read_u16(exe_bytes, coff_off).ok_or(UpdatePackageError::InvalidPeHeader)?;
    let characteristics =
        read_u16(exe_bytes, coff_off + 18).ok_or(UpdatePackageError::InvalidPeHeader)?;
    if (characteristics & IMAGE_FILE_EXECUTABLE_IMAGE) == 0
        || (characteristics & IMAGE_FILE_DLL) != 0
    {
        return Err(UpdatePackageError::InvalidPeHeader);
    }
    let expected_machine = if expect_32bit {
        PE_MACHINE_I386
    } else {
        PE_MACHINE_AMD64
    };
    if machine != expected_machine {
        return Err(UpdatePackageError::ArchMismatch {
            expect_32bit,
            found_machine: machine,
        });
    }
    Ok(())
}

/// Full verification & extraction pipeline for a downloaded CopyBox release asset.
pub fn extract_update_payload(
    raw_bytes: &[u8],
    is_zip: bool,
    expected_sha256: Option<&str>,
    expect_32bit: bool,
) -> Result<ExtractedUpdatePayload, UpdatePackageError> {
    if raw_bytes.len() > MAX_UPDATE_DOWNLOAD_BYTES {
        return Err(UpdatePackageError::PayloadTooLarge);
    }
    verify_optional_sha256(raw_bytes, expected_sha256)?;
    let payload = if is_zip {
        extract_from_zip(raw_bytes)?
    } else {
        if raw_bytes.len() > MAX_UPDATE_EXE_BYTES {
            return Err(UpdatePackageError::PayloadTooLarge);
        }
        ExtractedUpdatePayload {
            exe_bytes: raw_bytes.to_vec(),
            readme_bytes: None,
        }
    };
    validate_pe_binary(&payload.exe_bytes, expect_32bit)?;
    Ok(payload)
}

#[cfg(test)]
pub(crate) fn build_test_zip_store(entries: &[(&str, &[u8])]) -> Vec<u8> {
    build_test_zip_with_method(entries, 0, |b| b.to_vec())
}

#[cfg(test)]
fn build_test_zip_with_method(
    entries: &[(&str, &[u8])],
    method: u16,
    compress: impl Fn(&[u8]) -> Vec<u8>,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut cd = Vec::new();
    for (name, data) in entries {
        let local_off = out.len() as u32;
        let name_b = name.as_bytes();
        let crc = crc32_ieee(data);
        let comp = compress(data);
        out.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        out.extend_from_slice(&method.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name_b);
        out.extend_from_slice(&comp);

        cd.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&20u16.to_le_bytes());
        cd.extend_from_slice(&0x0800u16.to_le_bytes());
        cd.extend_from_slice(&method.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&crc.to_le_bytes());
        cd.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
        cd.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u16.to_le_bytes());
        cd.extend_from_slice(&0u32.to_le_bytes());
        cd.extend_from_slice(&local_off.to_le_bytes());
        cd.extend_from_slice(name_b);
    }
    let cd_off = out.len() as u32;
    let cd_size = cd.len() as u32;
    out.extend_from_slice(&cd);
    out.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(test)]
pub(crate) fn build_fake_pe(machine: u16, characteristics: u16) -> Vec<u8> {
    let mut exe = vec![0u8; 2048];
    exe[0..2].copy_from_slice(b"MZ");
    let e_lfanew: u32 = 0x80;
    exe[0x3C..0x40].copy_from_slice(&e_lfanew.to_le_bytes());
    let off = e_lfanew as usize;
    exe[off..off + 4].copy_from_slice(b"PE\0\0");
    exe[off + 4..off + 6].copy_from_slice(&machine.to_le_bytes());
    exe[off + 22..off + 24].copy_from_slice(&characteristics.to_le_bytes());
    exe
}

#[cfg(test)]
mod tests {
    use super::*;

    struct BitWriter {
        buf: Vec<u8>,
        cur: u64,
        bits: u32,
    }

    impl BitWriter {
        fn new() -> Self {
            Self {
                buf: Vec::new(),
                cur: 0,
                bits: 0,
            }
        }
        fn write_bits_lsb(&mut self, val: u32, n: u32) {
            self.cur |= (val as u64) << self.bits;
            self.bits += n;
            while self.bits >= 8 {
                self.buf.push((self.cur & 0xFF) as u8);
                self.cur >>= 8;
                self.bits -= 8;
            }
        }
        fn write_huff_msb(&mut self, code: u32, n: u32) {
            for i in (0..n).rev() {
                self.write_bits_lsb((code >> i) & 1, 1);
            }
        }
        fn align_byte(&mut self) {
            if self.bits > 0 {
                self.buf.push((self.cur & 0xFF) as u8);
                self.cur = 0;
                self.bits = 0;
            }
        }
        fn finish(mut self) -> Vec<u8> {
            self.align_byte();
            self.buf
        }
    }

    fn encode_fixed_lit(w: &mut BitWriter, sym: u16) {
        if sym <= 143 {
            w.write_huff_msb(0x30 + sym as u32, 8);
        } else if sym <= 255 {
            w.write_huff_msb(0x190 + (sym - 144) as u32, 9);
        } else if sym <= 279 {
            w.write_huff_msb((sym - 256) as u32, 7);
        } else {
            w.write_huff_msb(0xC0 + (sym - 280) as u32, 8);
        }
    }

    #[test]
    fn test_inflate_stored_fixed_dynamic_and_overlap_lz77() {
        // 1. Stored block (`BFINAL=1, BTYPE=00`)
        let raw_msg = b"Hello CopyBox Self-Update!";
        let mut ws = BitWriter::new();
        ws.write_bits_lsb(1, 1);
        ws.write_bits_lsb(0, 2);
        ws.align_byte();
        let l = raw_msg.len() as u16;
        ws.buf.extend_from_slice(&l.to_le_bytes());
        ws.buf.extend_from_slice(&(!l).to_le_bytes());
        ws.buf.extend_from_slice(raw_msg);
        assert_eq!(inflate_raw_deflate(&ws.finish(), 1024).unwrap(), raw_msg);

        // 2. Fixed Huffman (`BTYPE=01`) with overlapping LZ77 run: "A" + (len=6, dist=1) -> "AAAAAAA"
        let mut wf = BitWriter::new();
        wf.write_bits_lsb(1, 1);
        wf.write_bits_lsb(1, 2);
        encode_fixed_lit(&mut wf, b'A' as u16);
        encode_fixed_lit(&mut wf, 260); // length 6 (LEN_BASE[3] = 6, extra = 0)
        wf.write_huff_msb(0, 5); // distance 1
        encode_fixed_lit(&mut wf, b'!' as u16);
        encode_fixed_lit(&mut wf, 256); // EOB
        let fixed_bytes = wf.finish();
        assert_eq!(inflate_raw_deflate(&fixed_bytes, 1024).unwrap(), b"AAAAAAA!");
        // ZIP-bomb cap enforcement
        assert!(inflate_raw_deflate(&fixed_bytes, 5).is_err());

        // 3. Dynamic Huffman (`BTYPE=10`):
        //    lit/len lengths: sym 0..=256 where 'X'=88(len=2), 'Y'=89(len=2), EOB=256(len=2),
        //    len=3(sym 257, len=2) -> codes: 88->00, 89->01, 256->10, 257->11
        //    dist lengths: sym 0 (dist=1, len=1 -> code 0)
        //    code-length alphabet: CL 0 (len=2 -> 00), CL 1 (len=2 -> 01), CL 2 (len=2 -> 10), CL 18 (len=2 -> 11)
        let mut wd = BitWriter::new();
        wd.write_bits_lsb(1, 1); // BFINAL
        wd.write_bits_lsb(2, 2); // BTYPE = Dynamic
        wd.write_bits_lsb(258 - 257, 5); // HLIT = 258
        wd.write_bits_lsb(1 - 1, 5); // HDIST = 1
        wd.write_bits_lsb(19 - 4, 4); // HCLEN = 19
        let mut cl_lens = [0u32; 19];
        cl_lens[0] = 2;
        cl_lens[1] = 2;
        cl_lens[2] = 2;
        cl_lens[18] = 2;
        for &idx in &CL_ORDER {
            wd.write_bits_lsb(cl_lens[idx], 3);
        }
        // Emit 88 zeros: CL 18 + 77 (=88)
        wd.write_huff_msb(0b11, 2);
        wd.write_bits_lsb(88 - 11, 7);
        // sym 88 ('X') = 2, sym 89 ('Y') = 2
        wd.write_huff_msb(0b10, 2);
        wd.write_huff_msb(0b10, 2);
        // 166 zeros (90..=255): 138 + 28
        wd.write_huff_msb(0b11, 2);
        wd.write_bits_lsb(138 - 11, 7);
        wd.write_huff_msb(0b11, 2);
        wd.write_bits_lsb(28 - 11, 7);
        // sym 256 (EOB) = 2, sym 257 (len 3) = 2
        wd.write_huff_msb(0b10, 2);
        wd.write_huff_msb(0b10, 2);
        // dist sym 0 = 1
        wd.write_huff_msb(0b01, 2);
        // Stream payload: 'X', 'Y', (len=3, dist=1 -> "YYY"), EOB
        wd.write_huff_msb(0b00, 2);
        wd.write_huff_msb(0b01, 2);
        wd.write_huff_msb(0b11, 2);
        wd.write_huff_msb(0b0, 1);
        wd.write_huff_msb(0b10, 2);
        assert_eq!(inflate_raw_deflate(&wd.finish(), 1024).unwrap(), b"XYYYY");
    }

    #[test]
    fn test_extract_update_payload_zip_crc_sha256_and_pe_guards() {
        let pe64 = build_fake_pe(PE_MACHINE_AMD64, IMAGE_FILE_EXECUTABLE_IMAGE);
        let pe32 = build_fake_pe(PE_MACHINE_I386, IMAGE_FILE_EXECUTABLE_IMAGE);
        let pe_dll = build_fake_pe(PE_MACHINE_AMD64, IMAGE_FILE_EXECUTABLE_IMAGE | IMAGE_FILE_DLL);
        let readme = "CopyBox v5.2.4 说明".as_bytes();

        // Store ZIP containing CopyBox.exe + 使用说明.txt
        let zip_ok = build_test_zip_store(&[
            ("nested/../evil.exe", b"ignore"),
            ("CopyBox-v5.2.4/CopyBox.exe", &pe64),
            ("CopyBox-v5.2.4/使用说明.txt", readme),
        ]);
        let mut hasher = Sha256::new();
        hasher.update(&zip_ok);
        let good_sha = hex::encode(hasher.finalize());

        let extracted = extract_update_payload(&zip_ok, true, Some(&good_sha), false).unwrap();
        assert_eq!(extracted.exe_bytes, pe64);
        assert_eq!(extracted.readme_bytes.as_deref(), Some(readme));

        // Deflate (method 8, stored block) ZIP roundtrip
        let zip_deflate = build_test_zip_with_method(&[("CopyBox.exe", &pe32)], 8, |data| {
            let mut bw = BitWriter::new();
            bw.write_bits_lsb(1, 1);
            bw.write_bits_lsb(0, 2);
            bw.align_byte();
            let l = data.len() as u16;
            bw.buf.extend_from_slice(&l.to_le_bytes());
            bw.buf.extend_from_slice(&(!l).to_le_bytes());
            bw.buf.extend_from_slice(data);
            bw.finish()
        });
        let extracted32 = extract_update_payload(&zip_deflate, true, None, true).unwrap();
        assert_eq!(extracted32.exe_bytes, pe32);

        // SHA-256 mismatch rejected
        assert_eq!(
            extract_update_payload(&zip_ok, true, Some(&"0".repeat(64)), false).unwrap_err(),
            UpdatePackageError::Sha256Mismatch
        );

        // Arch mismatch rejected
        assert!(matches!(
            extract_update_payload(&zip_ok, true, None, true),
            Err(UpdatePackageError::ArchMismatch {
                expect_32bit: true,
                found_machine: PE_MACHINE_AMD64
            })
        ));

        // DLL & HTML spoof rejected
        assert_eq!(
            validate_pe_binary(&pe_dll, false),
            Err(UpdatePackageError::InvalidPeHeader)
        );
        assert_eq!(
            validate_pe_binary(b"<html>404 Not Found</html>", false),
            Err(UpdatePackageError::InvalidPeHeader)
        );

        // Corrupt CRC rejected
        let mut bad_crc_zip = zip_ok.clone();
        if let Some(pos) = bad_crc_zip.windows(4).position(|w| w == b"MZ\0\0") {
            bad_crc_zip[pos + 10] ^= 0xFF;
        }
        assert!(matches!(
            extract_update_payload(&bad_crc_zip, true, None, false),
            Err(UpdatePackageError::CorruptArchive(_))
        ));

        // Missing executable rejected
        let no_exe_zip = build_test_zip_store(&[("notes.txt", b"hello")]);
        assert_eq!(
            extract_update_payload(&no_exe_zip, true, None, false).unwrap_err(),
            UpdatePackageError::MissingExecutable
        );

        // Long (>9-bit) Huffman code forces slow-path fallback + missing EOB rejected
        let mut long_lens = [0u8; 257];
        // Complete-ish prefix lengths up to 11 bits: sym 0..=8 lengths 1..=9, sym 256=10, sym 9=10
        for s in 0..9 {
            long_lens[s] = (s + 1) as u8;
        }
        long_lens[9] = 10;
        long_lens[256] = 10;
        let long_tbl = HuffmanTable::from_code_lengths(&long_lens).unwrap();
        // Code for sym 256 (length 10) is 0b111111111_1 (canonical order: 9 is 0x3FE, 256 is 0x3FF)
        let mut wl = BitWriter::new();
        wl.write_huff_msb(0x3FE, 10);
        wl.write_huff_msb(0x3FF, 10);
        let raw_long = wl.finish();
        let mut br_l = BitReader::new(&raw_long);
        assert_eq!(long_tbl.decode(&mut br_l).unwrap(), 9);
        assert_eq!(long_tbl.decode(&mut br_l).unwrap(), 256);

        // Dynamic block missing EOB (sym 256 len = 0) must fail
        let mut w_noeob = BitWriter::new();
        w_noeob.write_bits_lsb(1, 1);
        w_noeob.write_bits_lsb(2, 2);
        w_noeob.write_bits_lsb(0, 5); // HLIT = 257
        w_noeob.write_bits_lsb(0, 5); // HDIST = 1
        w_noeob.write_bits_lsb(19 - 4, 4); // HCLEN = 19
        let mut cl = [0u32; 19];
        cl[0] = 2;
        cl[1] = 2;
        cl[18] = 1;
        for &idx in &CL_ORDER {
            w_noeob.write_bits_lsb(cl[idx], 3);
        }
        // CL 18 (len=1 -> 0), CL 0 (len=2 -> 10), CL 1 (len=2 -> 11)
        // Emit 258 zeros (all lit/len + dist = 0 => EOB missing)
        w_noeob.write_huff_msb(0b0, 1);
        w_noeob.write_bits_lsb(138 - 11, 7);
        w_noeob.write_huff_msb(0b0, 1);
        w_noeob.write_bits_lsb(120 - 11, 7);
        assert!(inflate_raw_deflate(&w_noeob.finish(), 1024).is_err());
    }

    #[test]
    fn test_real_portable_zip_archives_inflate_crc_and_pe_bench() {
        let cases = [
            (r"D:\bank\publish\CopyBox-v5.2.2-Windows-x64-Portable.zip", false),
            (r"D:\bank\publish\CopyBox-v5.2.2-Windows-x86-Portable.zip", true),
        ];
        for (path, is_32bit) in cases {
            let p = std::path::Path::new(path);
            if !p.exists() {
                continue;
            }
            let raw = std::fs::read(p).unwrap();
            let t0 = std::time::Instant::now();
            let extracted = extract_update_payload(&raw, true, None, is_32bit)
                .unwrap_or_else(|e| panic!("failed to extract {path}: {e}"));
            let elapsed_ms = t0.elapsed().as_millis();
            assert!(extracted.exe_bytes.len() > 2 * 1024 * 1024);
            eprintln!(
                "[REAL_ZIP_OK] {path} | zip={}B | exe={}B | readme={} | elapsed={}ms",
                raw.len(),
                extracted.exe_bytes.len(),
                extracted.readme_bytes.is_some(),
                elapsed_ms
            );
        }
    }
}
