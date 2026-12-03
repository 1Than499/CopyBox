/// Zero-dependency native ISO/IEC 18004 QR Code matrix generator
/// Byte Mode, ECC Level L, adaptive Version 1..6 (1:1 port of QrCodeHelper.cs)

const TOTAL_CODEWORDS: [usize; 7] = [0, 26, 44, 70, 100, 134, 172];
const DATA_CODEWORDS_L: [usize; 7] = [0, 19, 34, 55, 80, 108, 136];
const EC_CODEWORDS_PER_BLOCK_L: [usize; 7] = [0, 7, 10, 15, 20, 26, 18];
const NUM_BLOCKS_L: [usize; 7] = [0, 1, 1, 1, 1, 1, 2];
const ALIGNMENT_COORD: [usize; 7] = [0, 0, 18, 22, 26, 30, 34];

#[derive(Debug, Clone)]
pub struct QrMatrix {
    pub size: usize,
    pub modules: Vec<bool>,
}

impl QrMatrix {
    pub fn get(&self, r: usize, c: usize) -> bool {
        self.modules[r * self.size + c]
    }
}

pub fn encode_to_matrix(text: &str) -> QrMatrix {
    let mut payload = text.as_bytes().to_vec();
    let mut version = 1usize;
    while version <= 6 && payload.len() + 3 > DATA_CODEWORDS_L[version] {
        version += 1;
    }
    if version > 6 {
        version = 6;
        payload.truncate(DATA_CODEWORDS_L[6] - 3);
    }

    let data_cap = DATA_CODEWORDS_L[version];
    let data_cw = build_data_codewords(&payload, data_cap);
    let all_cw = build_final_message(&data_cw, version);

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
    QrMatrix { size, modules }
}

fn build_data_codewords(payload: &[u8], capacity_bytes: usize) -> Vec<u8> {
    let max_bits = capacity_bytes * 8;
    let mut bits = Vec::with_capacity(max_bits);

    let append_bits = |bits: &mut Vec<u8>, val: usize, len: usize| {
        for i in (0..len).rev() {
            if bits.len() < max_bits {
                bits.push(((val >> i) & 1) as u8);
            }
        }
    };

    append_bits(&mut bits, 0b0100, 4);
    append_bits(&mut bits, payload.len(), 8);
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

fn build_final_message(data_cw: &[u8], version: usize) -> Vec<u8> {
    let num_blocks = NUM_BLOCKS_L[version];
    let ec_len = EC_CODEWORDS_PER_BLOCK_L[version];
    let total_len = TOTAL_CODEWORDS[version];

    if num_blocks == 1 {
        let ec = compute_reed_solomon(data_cw, ec_len);
        let mut msg = Vec::with_capacity(total_len);
        msg.extend_from_slice(data_cw);
        msg.extend_from_slice(&ec);
        msg
    } else {
        let block_len = data_cw.len() / num_blocks;
        let mut data_blocks = Vec::with_capacity(num_blocks);
        let mut ec_blocks = Vec::with_capacity(num_blocks);
        for b in 0..num_blocks {
            let slice = &data_cw[b * block_len..(b + 1) * block_len];
            data_blocks.push(slice);
            ec_blocks.push(compute_reed_solomon(slice, ec_len));
        }

        let mut msg = Vec::with_capacity(total_len);
        for i in 0..block_len {
            for blk in &data_blocks {
                msg.push(blk[i]);
            }
        }
        for i in 0..ec_len {
            for blk in &ec_blocks {
                msg.push(blk[i]);
            }
        }
        msg
    }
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

    if version >= 2 {
        let a = ALIGNMENT_COORD[version] as isize;
        for dy in -2..=2isize {
            for dx in -2..=2isize {
                let dark = dx.abs().max(dy.abs()) != 1;
                set_fn(modules, is_fn, (a + dy) as usize, (a + dx) as usize, size, dark);
            }
        }
    }

    draw_format_bits(modules, is_fn, 0, size);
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

fn calculate_penalty(modules: &[bool], size: usize) -> usize {
    let mut penalty = 0usize;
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
    penalty
}
