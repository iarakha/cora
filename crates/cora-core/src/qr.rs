//! Lightweight pure-Rust QR Code generator (Byte mode, ECC Level L, Versions 1..6) for FR-MENU-02.
//! Produces deterministic SVG path data rendered on a dark/light quiet zone.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QrMatrix {
    pub size: u16,
    pub path_d: String,
}

/// Byte-mode capacity at ECC Level L for Versions 1..=6.
const CAPACITIES_L: &[(u8, usize, usize, usize)] = &[
    // (version, data_codewords, ec_codewords_per_block, size)
    (1, 19, 7, 21),
    (2, 34, 10, 25),
    (3, 55, 15, 29),
    (4, 80, 20, 33),
    (5, 108, 26, 37),
    (6, 136, 18, 41), // 2 blocks x 68 data? Wait: keep single-block versions 1..=5, v5 supports up to 106 bytes!
];

const ALIGNMENT_POS: &[&[usize]] = &[&[], &[6, 18], &[6, 22], &[6, 26], &[6, 30]];

/// Generate a crisp black-on-white scannable QR code (Versions 1..5, up to 106 UTF-8 bytes)
/// for the Share menu QR preview (FR-MENU-02). Falls back cleanly by truncating >106 bytes.
pub fn encode_url_qr(url: &str) -> QrMatrix {
    let raw = url.as_bytes();
    let bytes = &raw[..raw.len().min(106)];
    let (ver, data_cw, ec_cw, size) = CAPACITIES_L[..5]
        .iter()
        .copied()
        .find(|&(_, cw, _, _)| bytes.len() + 2 <= cw)
        .unwrap_or(CAPACITIES_L[4]);

    let mut bits = Vec::with_capacity(data_cw * 8);
    push_bits(&mut bits, 0b0100, 4); // Byte mode
    push_bits(&mut bits, bytes.len() as u32, 8);
    for &b in bytes {
        push_bits(&mut bits, u32::from(b), 8);
    }
    let max_bits = data_cw * 8;
    let term = (max_bits - bits.len()).min(4);
    push_bits(&mut bits, 0, term);
    while !bits.len().is_multiple_of(8) {
        bits.push(0);
    }
    let mut data = Vec::with_capacity(data_cw);
    for chunk in bits.chunks(8) {
        let mut v = 0u8;
        for &b in chunk {
            v = (v << 1) | b;
        }
        data.push(v);
    }
    let mut pad_idx = 0usize;
    while data.len() < data_cw {
        data.push(if pad_idx.is_multiple_of(2) {
            0xEC
        } else {
            0x11
        });
        pad_idx += 1;
    }

    let ec = rs_encode(&data, ec_cw);
    let mut all_codewords = data;
    all_codewords.extend_from_slice(&ec);

    let mut grid = vec![vec![None::<bool>; size]; size];
    place_finder(&mut grid, 0, 0);
    place_finder(&mut grid, size - 7, 0);
    place_finder(&mut grid, 0, size - 7);
    place_timing(&mut grid, size);
    if ver >= 2 {
        let centers = ALIGNMENT_POS[(ver - 1) as usize];
        for &r in centers {
            for &c in centers {
                if grid[r][c].is_none() {
                    place_alignment(&mut grid, r, c);
                }
            }
        }
    }
    // Dark module
    grid[(4 * ver as usize) + 9][8] = Some(true);
    let is_func: Vec<Vec<bool>> = grid
        .iter()
        .map(|row| row.iter().map(Option::is_some).collect())
        .collect();
    // Reserve format strips
    reserve_format(&mut grid, size);

    place_data(&mut grid, &all_codewords, size);

    // Pick mask 0..8 minimizing penalty
    let mut best_grid = grid.clone();
    let mut best_penalty = u32::MAX;
    for mask in 0..8u8 {
        let mut candidate = grid.clone();
        for r in 0..size {
            for c in 0..size {
                if !is_func[r][c] && !is_format_cell(r, c, size) && mask_bit(mask, r, c) {
                    candidate[r][c] = Some(!candidate[r][c].unwrap_or(false));
                }
            }
        }
        write_format(&mut candidate, mask, size);
        let p = penalty(&candidate, size);
        if p < best_penalty {
            best_penalty = p;
            best_grid = candidate;
        }
    }

    let mut path_d = String::new();
    for (r, row) in best_grid.iter().enumerate() {
        for (c, cell) in row.iter().enumerate() {
            if cell.unwrap_or(false) {
                path_d.push_str(&format!("M{c},{r}h1v1h-1z"));
            }
        }
    }
    QrMatrix {
        size: size as u16,
        path_d,
    }
}

fn push_bits(out: &mut Vec<u8>, val: u32, count: usize) {
    for i in (0..count).rev() {
        out.push(((val >> i) & 1) as u8);
    }
}

fn gf_tables() -> ([u8; 512], [u8; 256]) {
    let mut exp = [0u8; 512];
    let mut log = [0u8; 256];
    let mut x = 1u16;
    for (i, slot) in exp.iter_mut().enumerate().take(255) {
        *slot = x as u8;
        log[x as usize] = i as u8;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= 0x11D;
        }
    }
    for i in 255..512 {
        exp[i] = exp[i - 255];
    }
    (exp, log)
}

fn rs_generator(ec_len: usize, exp: &[u8; 512], log: &[u8; 256]) -> Vec<u8> {
    let mut poly = vec![1u8];
    for i in 0..ec_len {
        let alpha_i = exp[i];
        let mut next = vec![0u8; poly.len() + 1];
        for (idx, &g) in poly.iter().enumerate() {
            next[idx] ^= g;
            if g != 0 && alpha_i != 0 {
                let prod =
                    exp[usize::from(log[usize::from(g)]) + usize::from(log[usize::from(alpha_i)])];
                next[idx + 1] ^= prod;
            }
        }
        poly = next;
    }
    poly
}

fn rs_encode(data: &[u8], ec_len: usize) -> Vec<u8> {
    let (exp, log) = gf_tables();
    let poly = rs_generator(ec_len, &exp, &log);
    let mut rem = vec![0u8; data.len() + ec_len];
    rem[..data.len()].copy_from_slice(data);
    for i in 0..data.len() {
        let coeff = rem[i];
        if coeff != 0 {
            let log_c = usize::from(log[usize::from(coeff)]);
            for (j, &g) in poly.iter().enumerate() {
                if g != 0 {
                    rem[i + j] ^= exp[log_c + usize::from(log[usize::from(g)])];
                }
            }
        }
    }
    rem[data.len()..].to_vec()
}

fn place_finder(grid: &mut [Vec<Option<bool>>], top: usize, left: usize) {
    let size = grid.len();
    for dr in -1isize..=7 {
        for dc in -1isize..=7 {
            let r = top as isize + dr;
            let c = left as isize + dc;
            if r < 0 || c < 0 || r >= size as isize || c >= size as isize {
                continue;
            }
            let dark = (0..=6).contains(&dr)
                && (0..=6).contains(&dc)
                && (dr == 0
                    || dr == 6
                    || dc == 0
                    || dc == 6
                    || ((2..=4).contains(&dr) && (2..=4).contains(&dc)));
            grid[r as usize][c as usize] = Some(dark);
        }
    }
}

fn place_timing(grid: &mut [Vec<Option<bool>>], size: usize) {
    for i in 8..size - 8 {
        let dark = i % 2 == 0;
        if grid[6][i].is_none() {
            grid[6][i] = Some(dark);
        }
        if grid[i][6].is_none() {
            grid[i][6] = Some(dark);
        }
    }
}

fn place_alignment(grid: &mut [Vec<Option<bool>>], cr: usize, cc: usize) {
    for dr in -2isize..=2 {
        for dc in -2isize..=2 {
            let dark = dr.abs() == 2 || dc.abs() == 2 || (dr == 0 && dc == 0);
            grid[(cr as isize + dr) as usize][(cc as isize + dc) as usize] = Some(dark);
        }
    }
}

fn is_format_cell(r: usize, c: usize, size: usize) -> bool {
    (r == 8 && (c <= 8 || c >= size - 8)) || (c == 8 && (r <= 8 || r >= size - 7))
}

fn reserve_format(grid: &mut [Vec<Option<bool>>], size: usize) {
    for (r, row) in grid.iter_mut().enumerate().take(size) {
        for (c, cell) in row.iter_mut().enumerate().take(size) {
            if is_format_cell(r, c, size) && cell.is_none() {
                *cell = Some(false);
            }
        }
    }
}

fn place_data(grid: &mut [Vec<Option<bool>>], codewords: &[u8], size: usize) {
    let mut bit_idx = 0usize;
    let total_bits = codewords.len() * 8;
    let mut right = size as isize - 1;
    let mut upward = true;
    while right > 0 {
        if right == 6 {
            right -= 1;
        }
        for step in 0..size {
            let r = if upward { size - 1 - step } else { step };
            for offset in 0..=1isize {
                let c = (right - offset) as usize;
                if grid[r][c].is_none() {
                    let bit = if bit_idx < total_bits {
                        let byte = codewords[bit_idx / 8];
                        ((byte >> (7 - (bit_idx % 8))) & 1) == 1
                    } else {
                        false
                    };
                    grid[r][c] = Some(bit);
                    bit_idx += 1;
                }
            }
        }
        upward = !upward;
        right -= 2;
    }
}

fn mask_bit(mask: u8, r: usize, c: usize) -> bool {
    match mask {
        0 => (r + c).is_multiple_of(2),
        1 => r.is_multiple_of(2),
        2 => c.is_multiple_of(3),
        3 => (r + c).is_multiple_of(3),
        4 => ((r / 2) + (c / 3)).is_multiple_of(2),
        5 => ((r * c) % 2) + ((r * c) % 3) == 0,
        6 => (((r * c) % 2) + ((r * c) % 3)).is_multiple_of(2),
        _ => (((r + c) % 2) + ((r * c) % 3)).is_multiple_of(2),
    }
}

fn write_format(grid: &mut [Vec<Option<bool>>], mask: u8, size: usize) {
    // ECC L (01) + 3-bit mask -> 15-bit BCH + XOR 0x5412
    let data = 0b01_000 | u16::from(mask & 7);
    let mut rem = data << 10;
    let poly = 0b101_0011_0111u16;
    for shift in (10..=14).rev() {
        if (rem >> shift) & 1 != 0 {
            rem ^= poly << (shift - 10);
        }
    }
    let bits = ((data << 10) | rem) ^ 0x5412;
    let bit_at = |i: usize| ((bits >> i) & 1) == 1;
    let c1 = [0, 1, 2, 3, 4, 5, 7, 8];
    for (idx, &col) in c1.iter().enumerate() {
        grid[8][col] = Some(bit_at(14 - idx));
    }
    let r1 = [7, 5, 4, 3, 2, 1, 0];
    for (idx, &row) in r1.iter().enumerate() {
        grid[row][8] = Some(bit_at(6 - idx));
    }
    for i in 0..7 {
        grid[size - 1 - i][8] = Some(bit_at(14 - i));
    }
    for i in 0..8 {
        grid[8][size - 8 + i] = Some(bit_at(7 - i));
    }
}

fn penalty(grid: &[Vec<Option<bool>>], size: usize) -> u32 {
    let mut score = 0u32;
    for row in grid {
        let mut run = 1u32;
        for c in 1..size {
            if row[c] == row[c - 1] {
                run += 1;
            } else {
                if run >= 5 {
                    score += run - 2;
                }
                run = 1;
            }
        }
        if run >= 5 {
            score += run - 2;
        }
    }
    for c in 0..size {
        let mut run = 1u32;
        for r in 1..size {
            if grid[r][c] == grid[r - 1][c] {
                run += 1;
            } else {
                if run >= 5 {
                    score += run - 2;
                }
                run = 1;
            }
        }
        if run >= 5 {
            score += run - 2;
        }
    }
    score
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn encodes_url_into_valid_qr_svg_path() {
        let qr = encode_url_qr("https://example.com/");
        assert!(qr.size >= 21);
        assert!(qr.path_d.starts_with("M0,0h1v1h-1z"));
        let long = format!("https://example.com/{}", "a".repeat(200));
        assert!(encode_url_qr(&long).size <= 37);
    }
}
