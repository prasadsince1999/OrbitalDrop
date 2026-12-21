use std::f32::consts::{PI, TAU};

/// Deterministic fast PRNG (SplitMix64) for reproducible random particle clouds.
#[derive(Clone, Copy)]
struct Rng64(u64);

impl Rng64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
}

#[derive(Clone, Copy)]
struct CloudPalette {
    name: &'static str,
    mist_a: [f32; 3],
    mist_b: [f32; 3],
    spark: [f32; 3],
}

const CLOUD_PALETTES: [CloudPalette; 6] = [
    // Classic Apple Quick Start electric azure-blue particle cloud!
    CloudPalette {
        name: "AZURE CLOUD",
        mist_a: [56.0, 168.0, 255.0],
        mist_b: [96.0, 112.0, 255.0],
        spark: [224.0, 245.0, 255.0],
    },
    CloudPalette {
        name: "ANDROMEDA",
        mist_a: [56.0, 189.0, 248.0],
        mist_b: [168.0, 85.0, 247.0],
        spark: [238.0, 244.0, 255.0],
    },
    CloudPalette {
        name: "ORION",
        mist_a: [34.0, 211.0, 238.0],
        mist_b: [52.0, 211.0, 153.0],
        spark: [228.0, 255.0, 249.0],
    },
    CloudPalette {
        name: "SUPERNOVA",
        mist_a: [255.0, 108.0, 48.0],
        mist_b: [236.0, 72.0, 153.0],
        spark: [255.0, 238.0, 224.0],
    },
    CloudPalette {
        name: "NEBULA",
        mist_a: [192.0, 132.0, 252.0],
        mist_b: [56.0, 189.0, 248.0],
        spark: [248.0, 236.0, 255.0],
    },
    CloudPalette {
        name: "PULSAR",
        mist_a: [96.0, 165.0, 250.0],
        mist_b: [45.0, 212.0, 191.0],
        spark: [255.0, 248.0, 214.0],
    },
];

pub const RING_A_FRAC: f32 = 0.49;
pub const RING_B_FRAC: f32 = 0.67;
pub const HALO_RING_FRAC: f32 = 0.85;
pub const INNER_RING_FRAC: f32 = 0.31;
pub const ORB_RADIUS_FRAC: f32 = 0.46;

pub struct OrbitalCloudOutput {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub palette_name: &'static str,
    pub accent_rgb: [u8; 3],
    pub accent2_rgb: [u8; 3],
}

/// Computes CRC-12 (poly 0x80F, init 0xFFF) over the top 52 bits of `payload52`.
pub fn crc12(payload52: u64) -> u16 {
    let mut crc: u16 = 0x0FFF;
    for i in (0..52).rev() {
        let bit = ((payload52 >> i) & 1) as u16;
        let top = (crc >> 11) & 1;
        crc = (crc << 1) & 0x0FFF;
        if (top ^ bit) != 0 {
            crc ^= 0x080F;
        }
    }
    crc & 0x0FFF
}

/// Packs IPv4 + 6-digit PIN + CRC-12 into a 64-bit optical cloud codeword (MSB-first).
pub fn pack_cloud_bits(ip_str: &str, pin_str: &str) -> Result<u64, String> {
    let octets: Vec<u8> = ip_str
        .split('.')
        .map(|s| s.parse::<u8>().map_err(|_| format!("Invalid IPv4: {ip_str}")))
        .collect::<Result<Vec<_>, _>>()?;
    if octets.len() != 4 {
        return Err(format!("Expected IPv4 address, got {ip_str}"));
    }
    let ip_u32 = ((octets[0] as u32) << 24)
        | ((octets[1] as u32) << 16)
        | ((octets[2] as u32) << 8)
        | (octets[3] as u32);
    let pin_u32 = pin_str
        .trim()
        .parse::<u32>()
        .map_err(|_| format!("Invalid PIN: {pin_str}"))?;
    if pin_u32 > 999_999 {
        return Err(format!("PIN out of range: {pin_str}"));
    }
    let payload52 = ((ip_u32 as u64) << 20) | (pin_u32 as u64);
    let check = crc12(payload52) as u64;
    Ok((payload52 << 12) | check)
}

/// Unpacks a 64-bit codeword and validates its CRC-12 checksum.
pub fn unpack_cloud_bits(bits: u64) -> Option<(String, String)> {
    let payload52 = bits >> 12;
    let check = (bits & 0x0FFF) as u16;
    if crc12(payload52) != check {
        return None;
    }
    let ip_u32 = (payload52 >> 20) as u32;
    let pin_u32 = (payload52 & 0x000F_FFFF) as u32;
    let o0 = (ip_u32 >> 24) & 0xFF;
    let o1 = (ip_u32 >> 16) & 0xFF;
    let o2 = (ip_u32 >> 8) & 0xFF;
    let o3 = ip_u32 & 0xFF;
    if o0 == 0 || pin_u32 > 999_999 {
        return None;
    }
    Some((format!("{o0}.{o1}.{o2}.{o3}"), format!("{pin_u32:06}")))
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let u = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * u,
        a[1] + (b[1] - a[1]) * u,
        a[2] + (b[2] - a[2]) * u,
    ]
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn add_pixel(rgba: &mut [u8], w: usize, x: usize, y: usize, col: [f32; 3], alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.002 {
        return;
    }
    let i = (y * w + x) * 4;
    rgba[i] = (rgba[i] as f32 + col[0] * a).clamp(0.0, 255.0) as u8;
    rgba[i + 1] = (rgba[i + 1] as f32 + col[1] * a).clamp(0.0, 255.0) as u8;
    rgba[i + 2] = (rgba[i + 2] as f32 + col[2] * a).clamp(0.0, 255.0) as u8;
    rgba[i + 3] = rgba[i + 3].max((a * 255.0).clamp(0.0, 255.0) as u8);
}

fn set_pixel(rgba: &mut [u8], w: usize, x: usize, y: usize, col: [f32; 3], alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.002 {
        return;
    }
    let i = (y * w + x) * 4;
    let inv = 1.0 - a;
    rgba[i] = (col[0] * a + rgba[i] as f32 * inv).clamp(0.0, 255.0) as u8;
    rgba[i + 1] = (col[1] * a + rgba[i + 1] as f32 * inv).clamp(0.0, 255.0) as u8;
    rgba[i + 2] = (col[2] * a + rgba[i + 2] as f32 * inv).clamp(0.0, 255.0) as u8;
    rgba[i + 3] = rgba[i + 3].max((a * 255.0).clamp(0.0, 255.0) as u8);
}

/// Computes the exact `(x, y)` coordinates of bit `idx` (`0..64`) on the circular cloud orb.
fn bit_slot_pos(cx: f32, cy: f32, orb_r: f32, idx: usize) -> (f32, f32) {
    let ring_r = if idx < 32 {
        orb_r * RING_A_FRAC
    } else {
        orb_r * RING_B_FRAC
    };
    let slot = (idx % 32) as f32;
    let ang = -PI * 0.5 + (slot + 0.5) * (TAU / 32.0);
    (cx + ang.cos() * ring_r, cy + ang.sin() * ring_r)
}

/// Renders an Apple-inspired non-square **Orbital Particle Cloud** optical pairing sphere!
///
/// Visual design (matching Apple's swirling blue dot-cloud pairing reference — zero square QR!):
/// - Circular floating sphere of ~2,100 wispy organic blue/cyan/violet/orange cosmic particles
/// - Concentric calibration halo ring (`0.85R`) + inner horizon ring (`0.31R`) + bright Polaris star at 12 o'clock
/// - Two 32-star polar data rings (`0.49R` and `0.67R`) encoding `IPv4 (32b) + PIN (20b) + CRC-12 (12b)`
/// - Centered OrbitalDrop rocket emblem inside the orb core
pub fn render_orbital_cloud(
    ip_str: &str,
    pin_str: &str,
    seed: u64,
    size_px: usize,
) -> Result<OrbitalCloudOutput, String> {
    let codeword = pack_cloud_bits(ip_str, pin_str)?;
    let s = size_px.max(256);
    let sf = s as f32;
    let half = sf * 0.5;
    let orb_r = sf * ORB_RADIUS_FRAC;

    let mut rng = Rng64(seed ^ 0xC10D_5EED_CAFE_BABE);
    let pal = CLOUD_PALETTES[(rng.next_u64() as usize) % CLOUD_PALETTES.len()];
    let swirl_phase = rng.next_f32() * TAU;
    let wave_freq = 3.0 + (rng.next_u64() % 4) as f32;

    let mut rgba = vec![0u8; s * s * 4];

    // Precompute all 64 polar data slot coordinates so ambient particles never pollute bit troughs!
    let slots: Vec<(f32, f32, bool)> = (0..64)
        .map(|i| {
            let (bx, by) = bit_slot_pos(half, half, orb_r, i);
            let is_one = ((codeword >> (63 - i)) & 1) == 1;
            (bx, by, is_one)
        })
        .collect();

    // 1. Dark feathered cosmic sphere base + subtle internal volumetric mist
    for y in 0..s {
        for x in 0..s {
            let dx = x as f32 + 0.5 - half;
            let dy = y as f32 + 0.5 - half;
            let r = (dx * dx + dy * dy).sqrt();
            let rn = r / orb_r;
            if rn > 1.08 {
                continue;
            }
            let alpha = 1.0 - smoothstep(0.84, 1.08, rn);
            let ang = dy.atan2(dx);
            let swirl = ((ang * wave_freq + rn * 4.2 + swirl_phase).sin() * 0.5 + 0.5).powf(2.0);
            let mist = lerp3(pal.mist_a, pal.mist_b, (ang + swirl_phase).sin() * 0.5 + 0.5);
            // Keep the two data rings dark & clean so bright 1-bit star pearls pop at >6:1 contrast!
            let in_ring_a = (rn - RING_A_FRAC).abs() < 0.085;
            let in_ring_b = (rn - RING_B_FRAC).abs() < 0.085;
            let mist_scale = if in_ring_a || in_ring_b { 0.04 } else { 0.14 + 0.10 * swirl };
            let col = [
                3.0 + mist[0] * mist_scale,
                6.0 + mist[1] * mist_scale,
                15.0 + mist[2] * mist_scale,
            ];
            set_pixel(&mut rgba, s, x, y, col, alpha);
        }
    }

    // 2. Apple-style wispy swirling volumetric particle cloud (~2,100 dots!)
    let particle_count = 2100usize;
    let clear_r = orb_r * 0.068;
    for p_idx in 0..particle_count {
        // Cluster particles organically along an undulating outer spherical shell & swirling inner filaments
        let t = rng.next_f32() * TAU;
        let shell_mode = p_idx % 5;
        let rn = match shell_mode {
            0 | 1 => 0.77 + rng.next_f32() * 0.24 + (t * wave_freq + swirl_phase).sin() * 0.035,
            2 => 0.34 + rng.next_f32() * 0.10,
            3 => 0.55 + rng.next_f32() * 0.06,
            _ => 0.08 + rng.next_f32().sqrt() * 0.94,
        };
        if rn > 1.04 {
            continue;
        }
        let px = half + t.cos() * rn * orb_r;
        let py = half + t.sin() * rn * orb_r;
        if px < 2.0 || py < 2.0 || px >= sf - 2.0 || py >= sf - 2.0 {
            continue;
        }
        // Keep data bit slots strictly clean so ambient particles create the cloud WITHOUT adding bit noise!
        if slots
            .iter()
            .any(|&(sx, sy, _)| (px - sx).powi(2) + (py - sy).powi(2) < clear_r * clear_r)
        {
            continue;
        }
        let dot_r = 0.65 + rng.next_f32() * 1.45;
        let mix_t = (t + rn * 2.1 + swirl_phase).sin() * 0.5 + 0.5;
        let col = if rng.next_f32() > 0.80 {
            pal.spark
        } else {
            lerp3(pal.mist_a, pal.mist_b, mix_t)
        };
        let a = if shell_mode <= 1 {
            0.22 + rng.next_f32() * 0.52
        } else {
            0.14 + rng.next_f32() * 0.36
        };
        let b = (dot_r + 1.1).ceil() as i32;
        let ix = px.round() as i32;
        let iy = py.round() as i32;
        for dy in -b..=b {
            let yy = iy + dy;
            if yy < 0 || yy >= s as i32 {
                continue;
            }
            for dx in -b..=b {
                let xx = ix + dx;
                if xx < 0 || xx >= s as i32 {
                    continue;
                }
                let d = ((xx as f32 + 0.5 - px).powi(2) + (yy as f32 + 0.5 - py).powi(2)).sqrt();
                let cov = 1.0 - smoothstep(0.0, dot_r, d);
                add_pixel(&mut rgba, s, xx as usize, yy as usize, col, cov * a);
            }
        }
    }

    // 3. Outer Calibration Halo Ring (`0.85R`) + Inner Horizon Ring (`0.31R`) + Polaris North Star (`-90 deg`)
    let halo_r = orb_r * HALO_RING_FRAC;
    let halo_w = (orb_r * 0.017).max(1.8);
    let inner_r = orb_r * INNER_RING_FRAC;
    for y in 0..s {
        for x in 0..s {
            let dx = x as f32 + 0.5 - half;
            let dy = y as f32 + 0.5 - half;
            let r = (dx * dx + dy * dy).sqrt();
            let d_halo = (r - halo_r).abs();
            if d_halo < halo_w * 2.2 {
                let core = 1.0 - smoothstep(halo_w * 0.45, halo_w * 1.15, d_halo);
                let glow = (1.0 - smoothstep(0.0, halo_w * 2.2, d_halo)) * 0.42;
                let ang = dy.atan2(dx) + swirl_phase;
                let col = lerp3(pal.mist_a, pal.mist_b, ang.sin() * 0.5 + 0.5);
                add_pixel(&mut rgba, s, x, y, col, glow);
                add_pixel(&mut rgba, s, x, y, pal.spark, core * 0.85);
            }
            let d_in = (r - inner_r).abs();
            if d_in < halo_w * 1.4 {
                let cov = (1.0 - smoothstep(0.0, halo_w * 1.2, d_in)) * 0.48;
                add_pixel(&mut rgba, s, x, y, pal.mist_a, cov);
            }
        }
    }

    // Polaris North orientation star (12 o'clock on halo ring)
    let pol_x = half;
    let pol_y = half - halo_r;
    let pol_r = orb_r * 0.044;
    let pb = (pol_r * 2.6).ceil() as i32;
    for dy in -pb..=pb {
        let yy = (pol_y.round() as i32 + dy).clamp(0, s as i32 - 1) as usize;
        for dx in -pb..=pb {
            let xx = (pol_x.round() as i32 + dx).clamp(0, s as i32 - 1) as usize;
            let d = ((xx as f32 + 0.5 - pol_x).powi(2) + (yy as f32 + 0.5 - pol_y).powi(2)).sqrt();
            let halo = (1.0 - smoothstep(0.0, pol_r * 2.4, d)) * 0.65;
            let core = 1.0 - smoothstep(pol_r * 0.55, pol_r, d);
            add_pixel(&mut rgba, s, xx, yy, pal.mist_a, halo);
            add_pixel(&mut rgba, s, xx, yy, [255.0, 255.0, 255.0], core);
        }
    }

    // 4. Two 32-star polar data rings (`1` = crisp bright star pearl, `0` = deep dark void trough!)
    let bit_core_r = orb_r * 0.037;
    let bit_glow_r = orb_r * 0.056;
    for &(bx, by, is_one) in &slots {
        let rb = (bit_glow_r + 1.5).ceil() as i32;
        let ix = bx.round() as i32;
        let iy = by.round() as i32;
        for dy in -rb..=rb {
            let yy = iy + dy;
            if yy < 0 || yy >= s as i32 {
                continue;
            }
            for dx in -rb..=rb {
                let xx = ix + dx;
                if xx < 0 || xx >= s as i32 {
                    continue;
                }
                let d = ((xx as f32 + 0.5 - bx).powi(2) + (yy as f32 + 0.5 - by).powi(2)).sqrt();
                if is_one {
                    let glow = (1.0 - smoothstep(0.0, bit_glow_r, d)) * 0.55;
                    let core = 1.0 - smoothstep(bit_core_r * 0.65, bit_core_r, d);
                    add_pixel(&mut rgba, s, xx as usize, yy as usize, pal.mist_a, glow);
                    set_pixel(&mut rgba, s, xx as usize, yy as usize, [246.0, 251.0, 255.0], core);
                } else {
                    // Subtle faint nebula trough so 0-bits stay dark (<25 lum) yet visually harmonious
                    let dark_cov = 1.0 - smoothstep(bit_core_r * 0.6, bit_core_r * 1.15, d);
                    set_pixel(&mut rgba, s, xx as usize, yy as usize, [4.0, 8.0, 18.0], dark_cov * 0.92);
                }
            }
        }
    }

    // 5. Minimalist radiant stellar singularity core (zero awkward sticker icon — pure cosmic orb!)
    let core_max_r = orb_r * 0.24;
    let cb = (core_max_r + 2.0).ceil() as i32;
    let ic = half.round() as i32;
    for dy in -cb..=cb {
        let yy = ic + dy;
        if yy < 0 || yy >= s as i32 {
            continue;
        }
        for dx in -cb..=cb {
            let xx = ic + dx;
            if xx < 0 || xx >= s as i32 {
                continue;
            }
            let d = ((xx as f32 + 0.5 - half).powi(2) + (yy as f32 + 0.5 - half).powi(2)).sqrt();
            if d > core_max_r {
                continue;
            }
            let rn = d / core_max_r;
            let haze = (1.0 - smoothstep(0.0, 1.0, rn)).powf(2.0) * 0.42;
            let ring_d = (rn - 0.58).abs();
            let fine_ring = (1.0 - smoothstep(0.0, 0.14, ring_d)) * 0.36;
            let star_core = (1.0 - smoothstep(0.0, 0.16, rn)).powf(2.2) * 0.92;
            let mix_c = lerp3(pal.mist_a, pal.mist_b, rn);
            add_pixel(&mut rgba, s, xx as usize, yy as usize, mix_c, haze + fine_ring);
            add_pixel(&mut rgba, s, xx as usize, yy as usize, pal.spark, star_core);
        }
    }

    Ok(OrbitalCloudOutput {
        rgba,
        width: s,
        palette_name: pal.name,
        accent_rgb: [pal.mist_a[0] as u8, pal.mist_a[1] as u8, pal.mist_a[2] as u8],
        accent2_rgb: [pal.mist_b[0] as u8, pal.mist_b[1] as u8, pal.mist_b[2] as u8],
    })
}

/// Reference software decoder matching the Android camera `OrbitalCloudScanner.kt` algorithm bit-for-bit!
#[allow(dead_code)]
pub fn decode_orbital_cloud(rgba: &[u8], w: usize, h: usize, cx: f32, cy: f32, orb_r: f32) -> Option<(String, String)> {
    let luma = |x: f32, y: f32| -> f32 {
        let ix = x.round().clamp(0.0, (w - 1) as f32) as usize;
        let iy = y.round().clamp(0.0, (h - 1) as f32) as usize;
        let i = (iy * w + ix) * 4;
        0.299 * rgba[i] as f32 + 0.587 * rgba[i + 1] as f32 + 0.114 * rgba[i + 2] as f32
    };
    let sample_avg = |sx: f32, sy: f32, rad: f32| -> f32 {
        let mut sum = 0.0_f32;
        let mut cnt = 0.0_f32;
        let ir = rad.max(1.0).round() as i32;
        for dy in -ir..=ir {
            for dx in -ir..=ir {
                if dx * dx + dy * dy <= ir * ir {
                    sum += luma(sx + dx as f32, sy + dy as f32);
                    cnt += 1.0;
                }
            }
        }
        if cnt > 0.0 { sum / cnt } else { 0.0 }
    };

    let dot_r = (orb_r * 0.020).max(1.5);
    let vals: Vec<f32> = (0..64)
        .map(|i| {
            let (bx, by) = bit_slot_pos(cx, cy, orb_r, i);
            sample_avg(bx, by, dot_r)
        })
        .collect();
    let min_v = vals.iter().copied().fold(f32::INFINITY, f32::min);
    let max_v = vals.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    if max_v - min_v < 35.0 {
        return None;
    }
    let thresh = (min_v + max_v) * 0.5;
    let mut bits = 0u64;
    for (i, &v) in vals.iter().enumerate() {
        if v >= thresh {
            bits |= 1u64 << (63 - i);
        }
    }
    unpack_cloud_bits(bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_unpack_and_crc12_detect_single_bit_flips() {
        let packed = pack_cloud_bits("192.0.2.10", "847291").expect("pack ok");
        assert_eq!(
            unpack_cloud_bits(packed),
            Some(("192.0.2.10".to_string(), "847291".to_string()))
        );
        // Flipping ANY single bit across all 64 bits must be rejected by CRC-12!
        for b in 0..64 {
            assert_eq!(unpack_cloud_bits(packed ^ (1u64 << b)), None, "bit {b} slip");
        }
    }

    #[test]
    fn cloud_roundtrips_across_all_palettes_and_offsets() {
        for seed in 1u64..=12 {
            let out = render_orbital_cloud("192.168.137.1", "004291", seed * 1013 + 7, 512)
                .expect("render ok");
            let half = out.width as f32 * 0.5;
            let orb_r = out.width as f32 * ORB_RADIUS_FRAC;
            assert_eq!(
                decode_orbital_cloud(&out.rgba, out.width, out.width, half, half, orb_r),
                Some(("192.168.137.1".to_string(), "004291".to_string())),
                "failed exact decode seed={seed} ({})",
                out.palette_name
            );
            // Tolerate +/- 3px slight camera jitter
            assert_eq!(
                decode_orbital_cloud(&out.rgba, out.width, out.width, half + 3.0, half - 2.0, orb_r * 0.99),
                Some(("192.168.137.1".to_string(), "004291".to_string())),
                "failed jitter decode seed={seed}"
            );
        }
    }
}
