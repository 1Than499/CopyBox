/// Zero-dependency native ISO/IEC 18004 QR Code matrix generator.
/// Byte Mode, ECC Level L, adaptive Version 1..=20 (up to 858 UTF-8 bytes)
/// with UTF-8 char-boundary safe truncation and full ISO 18004 mask penalty scoring.

pub const MAX_QR_VERSION: usize = 20;
/// Maximum UTF-8 byte payload at Version 20-L (`861 data codewords - 3 header bytes`).
pub const MAX_QR_PAYLOAD_BYTES: usize = 858;

#[derive(Debug, Clone, Copy)]
struct QrVersionSpec {
    total_cw: usize,
    ec_per_block: usize,
    g1_blocks: usize,
    g1_data: usize,
    g2_blocks: usize,
    g2_data: usize,
}

impl QrVersionSpec {
    const fn data_codewords(&self) -> usize {
        self.g1_blocks * self.g1_data + self.g2_blocks * self.g2_data
    }
}

/// ISO/IEC 18004 Table 9 — ECC Level L, Versions 1..=20 (1-indexed).
const VERSION_SPECS_L: [QrVersionSpec; MAX_QR_VERSION + 1] = [
    QrVersionSpec { total_cw: 0, ec_per_block: 0, g1_blocks: 0, g1_data: 0, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 26, ec_per_block: 7, g1_blocks: 1, g1_data: 19, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 44, ec_per_block: 10, g1_blocks: 1, g1_data: 34, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 70, ec_per_block: 15, g1_blocks: 1, g1_data: 55, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 100, ec_per_block: 20, g1_blocks: 1, g1_data: 80, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 134, ec_per_block: 26, g1_blocks: 1, g1_data: 108, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 172, ec_per_block: 18, g1_blocks: 2, g1_data: 68, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 196, ec_per_block: 20, g1_blocks: 2, g1_data: 78, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 242, ec_per_block: 24, g1_blocks: 2, g1_data: 97, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 292, ec_per_block: 30, g1_blocks: 2, g1_data: 116, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 346, ec_per_block: 18, g1_blocks: 2, g1_data: 68, g2_blocks: 2, g2_data: 69 },
    QrVersionSpec { total_cw: 404, ec_per_block: 20, g1_blocks: 4, g1_data: 81, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 466, ec_per_block: 24, g1_blocks: 2, g1_data: 92, g2_blocks: 2, g2_data: 93 },
    QrVersionSpec { total_cw: 532, ec_per_block: 26, g1_blocks: 4, g1_data: 107, g2_blocks: 0, g2_data: 0 },
    QrVersionSpec { total_cw: 581, ec_per_block: 30, g1_blocks: 3, g1_data: 115, g2_blocks: 1, g2_data: 116 },
    QrVersionSpec { total_cw: 655, ec_per_block: 22, g1_blocks: 5, g1_data: 87, g2_blocks: 1, g2_data: 88 },
    QrVersionSpec { total_cw: 733, ec_per_block: 24, g1_blocks: 5, g1_data: 98, g2_blocks: 1, g2_data: 99 },
    QrVersionSpec { total_cw: 815, ec_per_block: 28, g1_blocks: 1, g1_data: 107, g2_blocks: 5, g2_data: 108 },
    QrVersionSpec { total_cw: 901, ec_per_block: 30, g1_blocks: 5, g1_data: 120, g2_blocks: 1, g2_data: 121 },
    QrVersionSpec { total_cw: 991, ec_per_block: 28, g1_blocks: 3, g1_data: 113, g2_blocks: 4, g2_data: 114 },
    QrVersionSpec { total_cw: 1085, ec_per_block: 28, g1_blocks: 3, g1_data: 107, g2_blocks: 5, g2_data: 108 },
];

/// ISO/IEC 18004 Annex E — Alignment pattern center coordinates, Versions 1..=20.
const ALIGNMENT_POSITIONS: [&[usize]; MAX_QR_VERSION + 1] = [
    &[],
    &[],
    &[6, 18],
    &[6, 22],
    &[6, 26],
    &[6, 30],
    &[6, 34],
    &[6, 22, 38],
    &[6, 24, 42],
    &[6, 26, 46],
    &[6, 28, 50],
    &[6, 30, 54],
    &[6, 32, 58],
    &[6, 34, 62],
    &[6, 26, 46, 66],
    &[6, 26, 48, 70],
    &[6, 26, 50, 74],
    &[6, 30, 54, 78],
    &[6, 30, 56, 82],
    &[6, 30, 58, 86],
    &[6, 34, 62, 90],
];

#[derive(Debug, Clone)]
pub struct QrMatrix {
    pub size: usize,
    pub modules: Vec<bool>,
}

impl QrMatrix {
    #[inline]
    pub fn get(&self, r: usize, c: usize) -> bool {
        if r >= self.size || c >= self.size {
            return false;
        }
        self.modules.get(r * self.size + c).copied().unwrap_or(false)
    }
}

#[derive(Debug, Clone)]
pub struct QrEncodeResult {
    pub matrix: QrMatrix,
    pub version: usize,
    pub truncated: bool,
    pub encoded_bytes: usize,
    pub max_bytes: usize,
    pub encoded_text: String,
}

#[inline]
fn max_payload_bytes_for_version(version: usize) -> usize {
    let data_cw = VERSION_SPECS_L[version].data_codewords();
    // Byte mode header: 4-bit mode + (8-bit count for V1..9 else 16-bit count for V10..26)
    // Fits into ceil(12/8)=2 bytes for V1..9 and ceil(20/8)=3 bytes for V10..20.
    let header_bytes = if version <= 9 { 2 } else { 3 };
    data_cw.saturating_sub(header_bytes)
}

/// Truncates `text` to at most `max_bytes` UTF-8 bytes strictly on a valid character boundary.
pub fn truncate_utf8_bytes(text: &str, max_bytes: usize) -> (&str, bool) {
    if text.len() <= max_bytes {
        return (text, false);
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    (&text[..end], true)
}

/// Encodes `text` into an adaptive ISO/IEC 18004 QR Code (Version 1..=20, ECC-L),
/// returning full metadata including exact UTF-8-safe truncation status.
pub fn encode_to_matrix_checked(text: &str) -> QrEncodeResult {
    let (safe_slice, truncated) = truncate_utf8_bytes(text, MAX_QR_PAYLOAD_BYTES);
    let payload = safe_slice.as_bytes();

    let mut version = 1usize;
    while version < MAX_QR_VERSION && payload.len() > max_payload_bytes_for_version(version) {
        version += 1;
    }

    let spec = VERSION_SPECS_L[version];
    let data_cw = build_data_codewords(payload, spec.data_codewords(), version);
    let all_cw = build_final_message(&data_cw, spec);

    let size = 17 + 4 * version;
    let mut modules = vec![false; size * size];
    let mut is_function = vec![false; size * size];

    draw_function_patterns(&mut modules, &mut is_function, version, size);
    draw_codewords(&mut modules, &is_function, &all_cw, size);

    let mut best_mask = 0u8;
    let mut min_penalty = usize::MAX;
    for m in 0..8u8 {
        let mut candidate = modules.clone();
        let mut fn_copy = is_function.clone();
        apply_mask(&mut candidate, &fn_copy, m, size);
        draw_format_bits(&mut candidate, &mut fn_copy, m, size);
        let pen = calculate_penalty(&candidate, size);
        if pen < min_penalty {
            min_penalty = pen;
            best_mask = m;
        }
    }

    apply_mask(&mut modules, &is_function, best_mask, size);
    draw_format_bits(&mut modules, &mut is_function, best_mask, size);

    QrEncodeResult {
        matrix: QrMatrix { size, modules },
        version,
        truncated,
        encoded_bytes: payload.len(),
        max_bytes: MAX_QR_PAYLOAD_BYTES,
        encoded_text: safe_slice.to_string(),
    }
}

pub fn encode_to_matrix(text: &str) -> QrMatrix {
    encode_to_matrix_checked(text).matrix
}

fn build_data_codewords(payload: &[u8], capacity_bytes: usize, version: usize) -> Vec<u8> {
    let max_bits = capacity_bytes * 8;
    let mut bits = Vec::with_capacity(max_bits);

    let append_bits = |bits: &mut Vec<u8>, val: usize, len: usize| {
        for i in (0..len).rev() {
            if bits.len() < max_bits {
                bits.push(((val >> i) & 1) as u8);
            }
        }
    };

    // Byte mode indicator (0100)
    append_bits(&mut bits, 0b0100, 4);
    // Character count indicator: 8 bits for V1..=9, 16 bits for V10..=26
    let count_bits = if version <= 9 { 8 } else { 16 };
    append_bits(&mut bits, payload.len(), count_bits);
    for &b in payload {
        append_bits(&mut bits, b as usize, 8);
    }

    let term = 4.min(max_bits.saturating_sub(bits.len()));
    append_bits(&mut bits, 0, term);

    if bits.len() % 8 != 0 {
        let pad_zero = 8 - (bits.len() % 8);
        append_bits(&mut bits, 0, pad_zero);
    }

    let mut result = vec![0u8; capacity_bytes];
    let byte_count = bits.len() / 8;
    for i in 0..byte_count {
        let mut b = 0u8;
        for j in 0..8 {
            b = (b << 1) | bits[i * 8 + j];
        }
        result[i] = b;
    }

    const PAD: [u8; 2] = [0xEC, 0x11];
    for (idx, slot) in result[byte_count..].iter_mut().enumerate() {
        *slot = PAD[idx & 1];
    }
    result
}

fn build_final_message(data_cw: &[u8], spec: QrVersionSpec) -> Vec<u8> {
    let total_blocks = spec.g1_blocks + spec.g2_blocks;
    let ec_len = spec.ec_per_block;

    let mut data_blocks: Vec<&[u8]> = Vec::with_capacity(total_blocks);
    let mut ec_blocks: Vec<Vec<u8>> = Vec::with_capacity(total_blocks);

    let mut offset = 0usize;
    for _ in 0..spec.g1_blocks {
        let slice = &data_cw[offset..offset + spec.g1_data];
        offset += spec.g1_data;
        data_blocks.push(slice);
        ec_blocks.push(compute_reed_solomon(slice, ec_len));
    }
    for _ in 0..spec.g2_blocks {
        let slice = &data_cw[offset..offset + spec.g2_data];
        offset += spec.g2_data;
        data_blocks.push(slice);
        ec_blocks.push(compute_reed_solomon(slice, ec_len));
    }

    let mut msg = Vec::with_capacity(spec.total_cw);
    let max_data_len = spec.g1_data.max(spec.g2_data);
    for i in 0..max_data_len {
        for blk in &data_blocks {
            if let Some(&byte) = blk.get(i) {
                msg.push(byte);
            }
        }
    }
    for i in 0..ec_len {
        for blk in &ec_blocks {
            msg.push(blk[i]);
        }
    }
    msg
}

fn compute_reed_solomon(data: &[u8], degree: usize) -> Vec<u8> {
    let mut gen = vec![0u8; degree];
    gen[degree - 1] = 1;
    let mut root: u8 = 1;
    for _ in 0..degree {
        for j in 0..degree {
            gen[j] = gf_multiply(gen[j], root);
            if j + 1 < degree {
                gen[j] ^= gen[j + 1];
            }
        }
        root = gf_multiply(root, 0x02);
    }

    let mut result = vec![0u8; degree];
    for &b in data {
        let factor = b ^ result[0];
        result.copy_within(1..degree, 0);
        result[degree - 1] = 0;
        for j in 0..degree {
            result[j] ^= gf_multiply(gen[j], factor);
        }
    }
    result
}

fn gf_multiply(x: u8, y: u8) -> u8 {
    let mut z: u16 = 0;
    for i in (0..8).rev() {
        z = (z << 1) ^ ((z >> 7) * 0x11D);
        z ^= (((y >> i) & 1) as u16) * (x as u16);
    }
    z as u8
}

#[inline]
fn set_fn(modules: &mut [bool], is_fn: &mut [bool], r: usize, c: usize, size: usize, dark: bool) {
    let idx = r * size + c;
    modules[idx] = dark;
    is_fn[idx] = true;
}

fn draw_function_patterns(modules: &mut [bool], is_fn: &mut [bool], version: usize, size: usize) {
    for i in 0..size {
        set_fn(modules, is_fn, 6, i, size, i % 2 == 0);
        set_fn(modules, is_fn, i, 6, size, i % 2 == 0);
    }

    draw_finder(modules, is_fn, 3, 3, size);
    draw_finder(modules, is_fn, (size - 4) as isize, 3, size);
    draw_finder(modules, is_fn, 3, (size - 4) as isize, size);

    // Alignment patterns (V2..=20), skipping the 3 corners overlapping finder patterns
    let coords = ALIGNMENT_POSITIONS[version];
    let last_finder_edge = size - 7;
    for &ar in coords {
        for &ac in coords {
            if (ar == 6 && ac == 6)
                || (ar == 6 && ac == last_finder_edge)
                || (ar == last_finder_edge && ac == 6)
            {
                continue;
            }
            for dy in -2..=2isize {
                for dx in -2..=2isize {
                    let dark = dx.abs().max(dy.abs()) != 1;
                    set_fn(
                        modules,
                        is_fn,
                        (ar as isize + dy) as usize,
                        (ac as isize + dx) as usize,
                        size,
                        dark,
                    );
                }
            }
        }
    }

    draw_format_bits(modules, is_fn, 0, size);
    if version >= 7 {
        draw_version_bits(modules, is_fn, version, size);
    }
}

fn draw_finder(modules: &mut [bool], is_fn: &mut [bool], cr: isize, cc: isize, size: usize) {
    let s = size as isize;
    for dy in -4..=4isize {
        for dx in -4..=4isize {
            let r = cr + dy;
            let c = cc + dx;
            if r >= 0 && r < s && c >= 0 && c < s {
                let dist = dx.abs().max(dy.abs());
                set_fn(modules, is_fn, r as usize, c as usize, size, dist != 2 && dist != 4);
            }
        }
    }
}

fn version_info_bits(version: usize) -> u32 {
    let mut rem = version as u32;
    for _ in 0..12 {
        rem = (rem << 1) ^ ((rem >> 11) * 0x1F25);
    }
    ((version as u32) << 12) | rem
}

fn draw_version_bits(modules: &mut [bool], is_fn: &mut [bool], version: usize, size: usize) {
    let bits = version_info_bits(version);
    for i in 0..18usize {
        let dark = ((bits >> i) & 1) != 0;
        let a = size - 11 + (i % 3);
        let b = i / 3;
        // Bottom-left 3x6 block & top-right 6x3 block
        set_fn(modules, is_fn, a, b, size, dark);
        set_fn(modules, is_fn, b, a, size, dark);
    }
}

fn draw_format_bits(modules: &mut [bool], is_fn: &mut [bool], mask: u8, size: usize) {
    let data: u32 = (0b01 << 3) | (mask as u32);
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    let bits = ((data << 10) | rem) ^ 0x5412;

    for i in 0..=5usize {
        set_fn(modules, is_fn, i, 8, size, ((bits >> i) & 1) != 0);
    }
    set_fn(modules, is_fn, 7, 8, size, ((bits >> 6) & 1) != 0);
    set_fn(modules, is_fn, 8, 8, size, ((bits >> 7) & 1) != 0);
    set_fn(modules, is_fn, 8, 7, size, ((bits >> 8) & 1) != 0);
    for i in 9..15usize {
        set_fn(modules, is_fn, 8, 14 - i, size, ((bits >> i) & 1) != 0);
    }
    for i in 0..8usize {
        set_fn(modules, is_fn, 8, size - 1 - i, size, ((bits >> i) & 1) != 0);
    }
    for i in 8..15usize {
        set_fn(modules, is_fn, size - 15 + i, 8, size, ((bits >> i) & 1) != 0);
    }
    set_fn(modules, is_fn, size - 8, 8, size, true);
}

fn draw_codewords(modules: &mut [bool], is_fn: &[bool], all_cw: &[u8], size: usize) {
    let mut i = 0usize;
    let total_bits = all_cw.len() * 8;
    let mut right = (size - 1) as isize;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        for vert in 0..size {
            for j in 0..2isize {
                let c = (right - j) as usize;
                let upward = ((right + 1) & 2) == 0;
                let r = if upward { size - 1 - vert } else { vert };
                let idx = r * size + c;
                if !is_fn[idx] && i < total_bits {
                    modules[idx] = ((all_cw[i >> 3] >> (7 - (i & 7))) & 1) != 0;
                    i += 1;
                }
            }
        }
        right -= 2;
    }
}

fn apply_mask(modules: &mut [bool], is_fn: &[bool], mask: u8, size: usize) {
    for r in 0..size {
        for c in 0..size {
            let idx = r * size + c;
            if is_fn[idx] {
                continue;
            }
            let invert = match mask {
                0 => (r + c) % 2 == 0,
                1 => r % 2 == 0,
                2 => c % 3 == 0,
                3 => (r + c) % 3 == 0,
                4 => (r / 2 + c / 3) % 2 == 0,
                5 => (r * c) % 2 + (r * c) % 3 == 0,
                6 => ((r * c) % 2 + (r * c) % 3) % 2 == 0,
                _ => ((r + c) % 2 + (r * c) % 3) % 2 == 0,
            };
            if invert {
                modules[idx] = !modules[idx];
            }
        }
    }
}

/// Full ISO/IEC 18004 Section 7.8.3.1 mask evaluation (Rules 1, 2, 3, and 4).
fn calculate_penalty(modules: &[bool], size: usize) -> usize {
    let mut penalty = 0usize;

    // Rule 1: Adjacent modules in row/column in same color
    for r in 0..size {
        let mut run_len = 1usize;
        for c in 1..size {
            if modules[r * size + c] == modules[r * size + c - 1] {
                run_len += 1;
                if run_len == 5 {
                    penalty += 3;
                } else if run_len > 5 {
                    penalty += 1;
                }
            } else {
                run_len = 1;
            }
        }
    }
    for c in 0..size {
        let mut run_len = 1usize;
        for r in 1..size {
            if modules[r * size + c] == modules[(r - 1) * size + c] {
                run_len += 1;
                if run_len == 5 {
                    penalty += 3;
                } else if run_len > 5 {
                    penalty += 1;
                }
            } else {
                run_len = 1;
            }
        }
    }

    // Rule 2: 2x2 blocks of modules in same color
    for r in 0..size.saturating_sub(1) {
        for c in 0..size.saturating_sub(1) {
            let color = modules[r * size + c];
            if color == modules[r * size + c + 1]
                && color == modules[(r + 1) * size + c]
                && color == modules[(r + 1) * size + c + 1]
            {
                penalty += 3;
            }
        }
    }

    // Rule 3: 1:1:3:1:1 finder-like patterns preceded or followed by 4 light modules
    const PAT_A: [bool; 11] = [true, false, true, true, true, false, true, false, false, false, false];
    const PAT_B: [bool; 11] = [false, false, false, false, true, false, true, true, true, false, true];
    if size >= 11 {
        for r in 0..size {
            let row = &modules[r * size..(r + 1) * size];
            for c in 0..=size - 11 {
                let win = &row[c..c + 11];
                if win == PAT_A || win == PAT_B {
                    penalty += 40;
                }
            }
        }
        for c in 0..size {
            for r in 0..=size - 11 {
                let mut match_a = true;
                let mut match_b = true;
                for k in 0..11 {
                    let v = modules[(r + k) * size + c];
                    if v != PAT_A[k] {
                        match_a = false;
                    }
                    if v != PAT_B[k] {
                        match_b = false;
                    }
                    if !match_a && !match_b {
                        break;
                    }
                }
                if match_a || match_b {
                    penalty += 40;
                }
            }
        }
    }

    // Rule 4: Proportion of dark modules deviation from 50% in 5% steps
    let total = size * size;
    let dark = modules.iter().filter(|&&m| m).count();
    let k = (dark * 20).abs_diff(total * 10) / total;
    penalty += k * 10;

    penalty
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_version_info_golay_codes_match_iso18004() {
        assert_eq!(version_info_bits(7), 0x07C94);
        assert_eq!(version_info_bits(10), 0x0A4D3);
        assert_eq!(version_info_bits(20), 0x149A6);
    }

    #[test]
    fn test_qr_utf8_cjk_truncation_and_high_versions() {
        // 100 CJK chars (300 UTF-8 bytes) previously got silently truncated at 133 bytes mid-char!
        let cn100 = "中文测试内容二维码".repeat(12); // 108 chars = 324 bytes -> V12, NOT truncated!
        let r1 = encode_to_matrix_checked(&cn100);
        assert!(!r1.truncated);
        assert_eq!(r1.encoded_text, cn100);
        assert!(r1.version >= 10 && r1.version <= MAX_QR_VERSION);
        assert_eq!(r1.matrix.size, 17 + 4 * r1.version);

        // Very long CJK text (>858 bytes) MUST truncate strictly on a UTF-8 char boundary!
        let huge_cn = "你好世界测试文本".repeat(200);
        let r2 = encode_to_matrix_checked(&huge_cn);
        assert!(r2.truncated);
        assert!(r2.encoded_bytes <= MAX_QR_PAYLOAD_BYTES);
        assert_eq!(r2.encoded_bytes % 3, 0); // Every CJK char is 3 bytes — zero split chars!
        assert!(huge_cn.starts_with(&r2.encoded_text));
        assert_eq!(r2.version, MAX_QR_VERSION);

        // Out-of-bounds matrix access safely returns false
        assert!(!r2.matrix.get(999, 999));
    }
}
