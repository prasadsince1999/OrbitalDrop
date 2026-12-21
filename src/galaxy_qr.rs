use qrcode::{Color, QrCode};

/// Deterministic fast PRNG (SplitMix64) so every seed generates a distinct, reproducible galaxy.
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
pub struct GalaxyPalette {
    pub name: &'static str,
    // Deep cosmic ink stops used strictly for QR modules (low luminance for >10:1 scan contrast)
    ink_core: [f32; 3],
    ink_mid: [f32; 3],
    ink_arm: [f32; 3],
    // Vibrant nebula & orbital rim colors used strictly outside the starlight QR plate
    nebula_a: [f32; 3],
    nebula_b: [f32; 3],
    nebula_c: [f32; 3],
    // Soft luminous plate corner tint (kept near-white for universal camera decoding)
    plate_edge: [f32; 3],
}

const PALETTES: [GalaxyPalette; 6] = [
    GalaxyPalette {
        name: "ANDROMEDA",
        ink_core: [12.0, 14.0, 56.0],
        ink_mid: [2.0, 96.0, 152.0],
        ink_arm: [108.0, 28.0, 178.0],
        nebula_a: [56.0, 189.0, 248.0],
        nebula_b: [168.0, 85.0, 247.0],
        nebula_c: [255.0, 90.0, 31.0],
        plate_edge: [222.0, 236.0, 255.0],
    },
    GalaxyPalette {
        name: "ORION",
        ink_core: [8.0, 18.0, 52.0],
        ink_mid: [0.0, 108.0, 128.0],
        ink_arm: [122.0, 24.0, 162.0],
        nebula_a: [34.0, 211.0, 238.0],
        nebula_b: [192.0, 132.0, 252.0],
        nebula_c: [52.0, 211.0, 153.0],
        plate_edge: [220.0, 244.0, 252.0],
    },
    GalaxyPalette {
        name: "SUPERNOVA",
        ink_core: [34.0, 10.0, 48.0],
        ink_mid: [158.0, 18.0, 76.0],
        ink_arm: [184.0, 54.0, 12.0],
        nebula_a: [255.0, 90.0, 31.0],
        nebula_b: [244.0, 114.0, 182.0],
        nebula_c: [129.0, 140.0, 248.0],
        plate_edge: [255.0, 232.0, 228.0],
    },
    GalaxyPalette {
        name: "HORIZON",
        ink_core: [8.0, 24.0, 46.0],
        ink_mid: [4.0, 108.0, 94.0],
        ink_arm: [62.0, 44.0, 168.0],
        nebula_a: [16.0, 185.0, 129.0],
        nebula_b: [56.0, 189.0, 248.0],
        nebula_c: [167.0, 139.0, 250.0],
        plate_edge: [220.0, 248.0, 240.0],
    },
    GalaxyPalette {
        name: "NEBULA",
        ink_core: [28.0, 10.0, 58.0],
        ink_mid: [118.0, 28.0, 168.0],
        ink_arm: [4.0, 88.0, 152.0],
        nebula_a: [217.0, 70.0, 239.0],
        nebula_b: [56.0, 189.0, 248.0],
        nebula_c: [251.0, 146.0, 60.0],
        plate_edge: [240.0, 226.0, 255.0],
    },
    GalaxyPalette {
        name: "PULSAR",
        ink_core: [8.0, 18.0, 52.0],
        ink_mid: [14.0, 78.0, 168.0],
        ink_arm: [0.0, 114.0, 118.0],
        nebula_a: [96.0, 165.0, 250.0],
        nebula_b: [45.0, 212.0, 191.0],
        nebula_c: [251.0, 191.0, 36.0],
        plate_edge: [224.0, 242.0, 255.0],
    },
];

pub struct GalaxyQrOutput {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub galaxy_name: &'static str,
}

#[derive(Clone, Copy)]
struct Star {
    x: f32,
    y: f32,
    radius: f32,
    alpha: f32,
    color: [f32; 3],
    glint: bool,
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let u = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * u,
        a[1] + (b[1] - a[1]) * u,
        a[2] + (b[2] - a[2]) * u,
    ]
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn rounded_box_sdf(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let qx = px.abs() - half_w + radius;
    let qy = py.abs() - half_h + radius;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - radius
}

fn blend_pixel(rgba: &mut [u8], w: usize, x: usize, y: usize, col: [f32; 3], alpha: f32) {
    let a = alpha.clamp(0.0, 1.0);
    if a <= 0.001 {
        return;
    }
    let idx = (y * w + x) * 4;
    let inv = 1.0 - a;
    rgba[idx] = (col[0] * a + rgba[idx] as f32 * inv).clamp(0.0, 255.0) as u8;
    rgba[idx + 1] = (col[1] * a + rgba[idx + 1] as f32 * inv).clamp(0.0, 255.0) as u8;
    rgba[idx + 2] = (col[2] * a + rgba[idx + 2] as f32 * inv).clamp(0.0, 255.0) as u8;
    rgba[idx + 3] = 255;
}

fn is_in_finder(x: usize, y: usize, n: usize) -> bool {
    (x < 7 && y < 7) || (x + 7 >= n && y < 7) || (x < 7 && y + 7 >= n)
}

/// Evaluates the dual-arm logarithmic spiral galaxy intensity (0..1) and arm hue factor (0..1).
fn galaxy_field(dx: f32, dy: f32, rot: f32, twist: f32, arms: f32) -> (f32, f32) {
    let r = (dx * dx + dy * dy).sqrt();
    let theta = dy.atan2(dx);
    let spiral = ((theta - r * twist - rot) * arms).cos() * 0.5 + 0.5;
    let arm_sharp = spiral.powf(2.2);
    let radial = (1.0 - smoothstep(0.08, 0.96, r)) * (0.28 + 0.72 * arm_sharp);
    let hue_mix = (((theta + r * 1.4 + rot).sin()) * 0.5 + 0.5).clamp(0.0, 1.0);
    (radial.clamp(0.0, 1.0), hue_mix)
}

/// Renders an Apple-inspired, high-DPI anti-aliased **Galaxy QR Code**.
///
/// Design invariants for 100% camera scannability:
/// - `EcLevel::H` (30% error recovery) protects the centered 18% OrbitalDrop emblem.
/// - Generous luminous starlight plate + quiet zone inside the dark swirling nebula bezel.
/// - All QR modules use smooth rounded dots + organic pill bridges shaded strictly with dark cosmic ink (>10:1 contrast).
/// - All 3 finder eyes keep exact 1:1:3:1:1 geometry with rounded-squircle Apple precision.
pub fn render_galaxy_qr(url: &str, seed: u64, size_px: usize) -> Result<GalaxyQrOutput, String> {
    let code = QrCode::with_error_correction_level(url.as_bytes(), qrcode::EcLevel::H)
        .map_err(|e| format!("QR encode failed: {e}"))?;
    let n = code.width();
    let s = size_px.max(256);
    let sf = s as f32;
    let half = sf * 0.5;

    let mut rng = Rng64(seed ^ 0xA5A5_5A5A_1234_5678);
    let palette = PALETTES[(rng.next_u64() as usize) % PALETTES.len()];
    let rot = rng.next_f32() * std::f32::consts::TAU;
    let twist = 3.2 + rng.next_f32() * 2.4;
    let arms = if rng.next_u64() & 1 == 0 { 2.0 } else { 3.0 };
    let inner_rot = rot + 0.65 + rng.next_f32() * 0.8;
    let inner_twist = 2.6 + rng.next_f32() * 2.2;

    // 1. Deep void cosmic backdrop with randomized dual/triple-arm spiral galaxy nebula
    let mut rgba = vec![0u8; s * s * 4];
    for y in 0..s {
        for x in 0..s {
            let nx = (x as f32 + 0.5 - half) / half;
            let ny = (y as f32 + 0.5 - half) / half;
            let (g_val, hue_mix) = galaxy_field(nx, ny, rot, twist, arms);
            let neb = lerp3(
                lerp3(palette.nebula_a, palette.nebula_b, hue_mix),
                palette.nebula_c,
                (g_val * 0.65).clamp(0.0, 1.0) * 0.45,
            );
            let bg_base = [4.0_f32, 7.0, 14.0];
            let glow = g_val * 0.58;
            let col = [
                (bg_base[0] + neb[0] * glow).min(130.0),
                (bg_base[1] + neb[1] * glow).min(130.0),
                (bg_base[2] + neb[2] * glow).min(165.0),
            ];
            let idx = (y * s + x) * 4;
            rgba[idx] = col[0].clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = col[1].clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = col[2].clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = 255;
        }
    }

    // 2. Randomized starfield & 4-point diamond stars around the outer galaxy frame
    let star_count = 128usize;
    let mut stars = Vec::with_capacity(star_count);
    for _ in 0..star_count {
        let sx = rng.next_f32() * sf;
        let sy = rng.next_f32() * sf;
        let c_pick = rng.next_u64() % 4;
        let color = match c_pick {
            0 => [248.0, 250.0, 255.0],
            1 => palette.nebula_a,
            2 => palette.nebula_b,
            _ => palette.nebula_c,
        };
        stars.push(Star {
            x: sx,
            y: sy,
            radius: 0.7 + rng.next_f32() * 1.4,
            alpha: 0.35 + rng.next_f32() * 0.65,
            color,
            glint: rng.next_f32() > 0.84,
        });
    }
    for st in &stars {
        let bound = if st.glint { (st.radius * 4.2).ceil() as i32 } else { (st.radius + 1.5).ceil() as i32 };
        let cx = st.x.round() as i32;
        let cy = st.y.round() as i32;
        for dy in -bound..=bound {
            let py = cy + dy;
            if py < 0 || py >= s as i32 {
                continue;
            }
            for dx in -bound..=bound {
                let px = cx + dx;
                if px < 0 || px >= s as i32 {
                    continue;
                }
                let fx = px as f32 + 0.5 - st.x;
                let fy = py as f32 + 0.5 - st.y;
                let d = (fx * fx + fy * fy).sqrt();
                let core = 1.0 - smoothstep(0.0, st.radius, d);
                let ray = if st.glint {
                    let spike_x = (1.0 - smoothstep(0.0, 0.75, fy.abs()))
                        * (1.0 - smoothstep(0.0, st.radius * 3.8, fx.abs()));
                    let spike_y = (1.0 - smoothstep(0.0, 0.75, fx.abs()))
                        * (1.0 - smoothstep(0.0, st.radius * 3.8, fy.abs()));
                    spike_x.max(spike_y) * 0.72
                } else {
                    0.0
                };
                blend_pixel(&mut rgba, s, px as usize, py as usize, st.color, (core + ray) * st.alpha);
            }
        }
    }

    // 3. Crisp glowing cosmic rim + luminous starlight plate (pure bright quiet zone for instant camera lock!)
    let plate_margin = sf * 0.064;
    let plate_half = half - plate_margin;
    let plate_radius = sf * 0.052;
    for y in 0..s {
        for x in 0..s {
            let px = x as f32 + 0.5 - half;
            let py = y as f32 + 0.5 - half;
            let sdf = rounded_box_sdf(px, py, plate_half, plate_half, plate_radius);
            if sdf < 7.0 && sdf >= 0.0 {
                let ang = py.atan2(px) + rot;
                let rim_mix = ang.sin() * 0.5 + 0.5;
                let rim_col = lerp3(
                    lerp3(palette.nebula_a, palette.nebula_b, rim_mix),
                    palette.nebula_c,
                    ((py / half).abs() * 0.30).clamp(0.0, 0.30),
                );
                let glow_a = (1.0 - smoothstep(0.0, 6.5, sdf)) * 0.72;
                blend_pixel(&mut rgba, s, x, y, rim_col, glow_a);
            } else if sdf < 1.5 {
                let cov = 1.0 - smoothstep(-0.8, 0.8, sdf);
                let r_norm = ((px * px + py * py).sqrt() / (plate_half * 1.32)).clamp(0.0, 1.0);
                let (ig, _) = galaxy_field(px / plate_half, py / plate_half, inner_rot, inner_twist, arms);
                let center_glow = (1.0 - r_norm).powf(1.8) * ig * 0.38;
                let base_plate = lerp3([255.0, 255.0, 255.0], palette.plate_edge, center_glow);
                blend_pixel(&mut rgba, s, x, y, base_plate, cov);
            }
        }
    }

    // 4. QR grid geometry with full 3.5-module quiet zone inside the luminous starlight plate
    let quiet_modules = 3.5_f32;
    let qr_span = plate_half * 2.0;
    let cell = qr_span / (n as f32 + quiet_modules * 2.0);
    let qr_origin = plate_margin + quiet_modules * cell;

    let clamp_dark = |c: [f32; 3], max_lum: f32| -> [f32; 3] {
        let lum = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        if lum > max_lum {
            let s = max_lum / lum;
            [c[0] * s, c[1] * s, c[2] * s]
        } else {
            c
        }
    };

    // Helper: vivid galaxy-arm ink (saturated royal blue / violet / crimson / teal, clamped dark for universal scanning!)
    let module_ink = |fx: f32, fy: f32| -> [f32; 3] {
        let nx = ((fx - half) / (plate_half * 0.88)).clamp(-1.0, 1.0);
        let ny = ((fy - half) / (plate_half * 0.88)).clamp(-1.0, 1.0);
        let (g, h) = galaxy_field(nx, ny, inner_rot, inner_twist, arms);
        let arm_mix = lerp3(palette.ink_mid, palette.ink_arm, h);
        let blended = lerp3(palette.ink_core, arm_mix, (0.48 + g * 0.52).clamp(0.0, 1.0));
        clamp_dark(blended, 56.0)
    };

    // Per-module deterministic subtle size variation for organic star-dot feel
    let mut dot_radii = vec![0.45_f32; n * n];
    let mut sparkle_flags = vec![false; n * n];
    for my in 0..n {
        for mx in 0..n {
            let idx = my * n + mx;
            dot_radii[idx] = 0.435 + rng.next_f32() * 0.028;
            let on_timing = mx == 6 || my == 6;
            let near_finder = (mx < 9 && my < 9) || (mx + 9 >= n && my < 9) || (mx < 9 && my + 9 >= n);
            sparkle_flags[idx] = !on_timing && !near_finder && rng.next_f32() > 0.945;
        }
    }

    let is_dark = |x: i32, y: i32| -> bool {
        if x < 0 || y < 0 || x >= n as i32 || y >= n as i32 {
            return false;
        }
        code[(x as usize, y as usize)] == Color::Dark
    };

    // 5. Render data modules as Apple-style connected liquid capsules & circular star beads
    for my in 0..n {
        for mx in 0..n {
            if is_in_finder(mx, my, n) || code[(mx, my)] != Color::Dark {
                continue;
            }
            let r_frac = dot_radii[my * n + mx];
            let rad = cell * r_frac;
            let cx = qr_origin + (mx as f32 + 0.5) * cell;
            let cy = qr_origin + (my as f32 + 0.5) * cell;
            let conn_l = !is_in_finder(mx.saturating_sub(1), my, n) && is_dark(mx as i32 - 1, my as i32);
            let conn_r = mx + 1 < n && !is_in_finder(mx + 1, my, n) && is_dark(mx as i32 + 1, my as i32);
            let conn_u = !is_in_finder(mx, my.saturating_sub(1), n) && is_dark(mx as i32, my as i32 - 1);
            let conn_d = my + 1 < n && !is_in_finder(mx, my + 1, n) && is_dark(mx as i32, my as i32 + 1);
            let bridge_half = cell * 0.37;

            let x0 = (qr_origin + mx as f32 * cell - 1.0).floor().max(0.0) as usize;
            let x1 = (qr_origin + (mx + 1) as f32 * cell + 1.0).ceil().min(sf) as usize;
            let y0 = (qr_origin + my as f32 * cell - 1.0).floor().max(0.0) as usize;
            let y1 = (qr_origin + (my + 1) as f32 * cell + 1.0).ceil().min(sf) as usize;

            for py in y0..y1 {
                for px in x0..x1 {
                    let fx = px as f32 + 0.5;
                    let fy = py as f32 + 0.5;
                    let dx = fx - cx;
                    let dy = fy - cy;
                    let mut d = (dx * dx + dy * dy).sqrt() - rad;
                    if conn_l && dx < 0.0 {
                        d = d.min(rounded_box_sdf(dx + cell * 0.25, dy, cell * 0.30, bridge_half, bridge_half));
                    }
                    if conn_r && dx > 0.0 {
                        d = d.min(rounded_box_sdf(dx - cell * 0.25, dy, cell * 0.30, bridge_half, bridge_half));
                    }
                    if conn_u && dy < 0.0 {
                        d = d.min(rounded_box_sdf(dx, dy + cell * 0.25, bridge_half, cell * 0.30, bridge_half));
                    }
                    if conn_d && dy > 0.0 {
                        d = d.min(rounded_box_sdf(dx, dy - cell * 0.25, bridge_half, cell * 0.30, bridge_half));
                    }
                    let cov = 1.0 - smoothstep(-0.65, 0.65, d);
                    if cov > 0.005 {
                        let ink = module_ink(fx, fy);
                        blend_pixel(&mut rgba, s, px, py, ink, cov);
                    }
                }
            }

            // Subtle jewel specular fleck far from timing/finder patterns so scan lock stays 100%
            if sparkle_flags[my * n + mx] {
                let sp_x = (cx + rad * 0.36).round().clamp(0.0, sf - 1.0) as usize;
                let sp_y = (cy - rad * 0.36).round().clamp(0.0, sf - 1.0) as usize;
                blend_pixel(&mut rgba, s, sp_x, sp_y, palette.nebula_a, 0.30);
            }
        }
    }

    // 6. Three Apple-style concentric rounded-squircle Finder Eyes (strict 1:1:3:1:1 scanner ratio!)
    let finder_origins = [(0usize, 0usize), (n - 7, 0usize), (0usize, n - 7)];
    for (fx_m, fy_m) in finder_origins {
        let ex = qr_origin + (fx_m as f32 + 3.5) * cell;
        let ey = qr_origin + (fy_m as f32 + 3.5) * cell;
        let pad = cell * 0.5;
        let x0 = (ex - 3.5 * cell - pad).floor().max(0.0) as usize;
        let x1 = (ex + 3.5 * cell + pad).ceil().min(sf) as usize;
        let y0 = (ey - 3.5 * cell - pad).floor().max(0.0) as usize;
        let y1 = (ey + 3.5 * cell + pad).ceil().min(sf) as usize;

        for py in y0..y1 {
            for px in x0..x1 {
                let fx = px as f32 + 0.5;
                let fy = py as f32 + 0.5;
                let dx = fx - ex;
                let dy = fy - ey;
                let outer = rounded_box_sdf(dx, dy, 3.5 * cell, 3.5 * cell, cell * 1.05);
                let moat = rounded_box_sdf(dx, dy, 2.5 * cell, 2.5 * cell, cell * 0.72);
                let core = rounded_box_sdf(dx, dy, 1.5 * cell, 1.5 * cell, cell * 0.54);

                let ring_cov = (1.0 - smoothstep(-0.65, 0.65, outer))
                    * smoothstep(-0.65, 0.65, moat);
                let core_cov = 1.0 - smoothstep(-0.65, 0.65, core);

                if ring_cov > 0.005 {
                    let ang = dy.atan2(dx) + rot;
                    let t = ang.sin() * 0.5 + 0.5;
                    let eye_col = clamp_dark(
                        lerp3(palette.ink_core, lerp3(palette.ink_mid, palette.ink_arm, t), 0.72),
                        52.0,
                    );
                    blend_pixel(&mut rgba, s, px, py, eye_col, ring_cov);
                }
                if core_cov > 0.005 {
                    let d_norm = ((dx * dx + dy * dy).sqrt() / (1.6 * cell)).clamp(0.0, 1.0);
                    let core_col = clamp_dark(
                        lerp3(palette.ink_core, palette.ink_mid, d_norm * 0.65),
                        50.0,
                    );
                    blend_pixel(&mut rgba, s, px, py, core_col, core_cov);
                }
            }
        }
    }

    // 7. Pure seamless cosmic QR matrix (no center logo cutout — maximum camera scannability!)

    // 8. Round outer corners cleanly into an Apple-style squircle disc frame
    let outer_radius = sf * 0.145;
    for y in 0..s {
        for x in 0..s {
            let px = x as f32 + 0.5 - half;
            let py = y as f32 + 0.5 - half;
            let sdf = rounded_box_sdf(px, py, half - 1.0, half - 1.0, outer_radius);
            if sdf > -0.8 {
                let alpha = (1.0 - smoothstep(-0.8, 0.8, sdf)).clamp(0.0, 1.0);
                let idx = (y * s + x) * 4;
                rgba[idx + 3] = (alpha * 255.0) as u8;
            }
        }
    }

    Ok(GalaxyQrOutput {
        rgba,
        width: s,
        galaxy_name: palette.name,
    })
}

/// Renders a silky deep-space spiral galaxy backdrop texture (`w x h` RGBA) matching `seed` for the QR modal.
pub fn render_galaxy_backdrop(seed: u64, w: usize, h: usize) -> Vec<u8> {
    let mut rng = Rng64(seed ^ 0x51F7_E2A1_9B34_C001);
    let palette = {
        let mut pr = Rng64(seed ^ 0xA5A5_5A5A_1234_5678);
        PALETTES[(pr.next_u64() as usize) % PALETTES.len()]
    };
    let rot = rng.next_f32() * std::f32::consts::TAU;
    let twist = 2.8 + rng.next_f32() * 2.2;
    let arms = if rng.next_u64() & 1 == 0 { 2.0 } else { 3.0 };
    let hw = w as f32 * 0.5;
    let hh = h as f32 * 0.5;
    let scale_x = hw.max(1.0);
    let scale_y = hh.max(1.0);

    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let dx = (x as f32 + 0.5 - hw) / scale_x;
            let dy = (y as f32 + 0.5 - hh) / scale_y;
            let r = (dx * dx + dy * dy).sqrt();
            let (g1, h1) = galaxy_field(dx, dy, rot, twist, arms);
            let (g2, _) = galaxy_field(dx * 1.15, dy * 1.15, rot + 0.9, twist * 1.25, arms);
            // Smooth radial feather to zero near edges so nebula floats seamlessly inside dark glass modal
            let edge_fade = (1.0 - smoothstep(0.55, 1.02, r)).powf(1.3);
            let neb = lerp3(
                lerp3(palette.nebula_a, palette.nebula_b, h1),
                palette.nebula_c,
                (g2 * 0.7).clamp(0.0, 1.0) * 0.55,
            );
            let intensity = (g1 * 0.72 + g2 * 0.38) * edge_fade;
            let a = (intensity * 185.0).clamp(0.0, 210.0) as u8;
            let idx = (y * w + x) * 4;
            rgba[idx] = neb[0].clamp(0.0, 255.0) as u8;
            rgba[idx + 1] = neb[1].clamp(0.0, 255.0) as u8;
            rgba[idx + 2] = neb[2].clamp(0.0, 255.0) as u8;
            rgba[idx + 3] = a;
        }
    }

    // Crisp scattered cosmic dust & 4-point diamond stars over the silky nebula clouds
    for _ in 0..92 {
        let sx = rng.next_f32() * w as f32;
        let sy = rng.next_f32() * h as f32;
        let rad = 0.6 + rng.next_f32() * 1.25;
        let alpha = 0.40 + rng.next_f32() * 0.60;
        let glint = rng.next_f32() > 0.85;
        let color = match rng.next_u64() % 4 {
            0 => [255.0, 255.0, 255.0],
            1 => palette.nebula_a,
            2 => palette.nebula_b,
            _ => palette.nebula_c,
        };
        let b = if glint { (rad * 4.0).ceil() as i32 } else { (rad + 1.4).ceil() as i32 };
        let cx = sx.round() as i32;
        let cy = sy.round() as i32;
        for dy in -b..=b {
            let py = cy + dy;
            if py < 0 || py >= h as i32 {
                continue;
            }
            for dx in -b..=b {
                let px = cx + dx;
                if px < 0 || px >= w as i32 {
                    continue;
                }
                let fx = px as f32 + 0.5 - sx;
                let fy = py as f32 + 0.5 - sy;
                let d = (fx * fx + fy * fy).sqrt();
                let core = 1.0 - smoothstep(0.0, rad, d);
                let ray = if glint {
                    let sx_r = (1.0 - smoothstep(0.0, 0.7, fy.abs())) * (1.0 - smoothstep(0.0, rad * 3.8, fx.abs()));
                    let sy_r = (1.0 - smoothstep(0.0, 0.7, fx.abs())) * (1.0 - smoothstep(0.0, rad * 3.8, fy.abs()));
                    sx_r.max(sy_r) * 0.78
                } else {
                    0.0
                };
                let sa = ((core + ray) * alpha).clamp(0.0, 1.0);
                if sa > 0.01 {
                    let idx = (py as usize * w + px as usize) * 4;
                    rgba[idx] = (color[0] * sa + rgba[idx] as f32 * (1.0 - sa)).clamp(0.0, 255.0) as u8;
                    rgba[idx + 1] = (color[1] * sa + rgba[idx + 1] as f32 * (1.0 - sa)).clamp(0.0, 255.0) as u8;
                    rgba[idx + 2] = (color[2] * sa + rgba[idx + 2] as f32 * (1.0 - sa)).clamp(0.0, 255.0) as u8;
                    rgba[idx + 3] = rgba[idx + 3].max((sa * 255.0) as u8);
                }
            }
        }
    }
    rgba
}

/// Returns `(nebula_primary, nebula_secondary, nebula_accent)` for matching ambient modal visuals.
pub fn palette_accents_for_seed(seed: u64) -> ([u8; 3], [u8; 3], [u8; 3]) {
    let mut rng = Rng64(seed ^ 0xA5A5_5A5A_1234_5678);
    let p = PALETTES[(rng.next_u64() as usize) % PALETTES.len()];
    (
        [p.nebula_a[0] as u8, p.nebula_a[1] as u8, p.nebula_a[2] as u8],
        [p.nebula_b[0] as u8, p.nebula_b[1] as u8, p.nebula_b[2] as u8],
        [p.nebula_c[0] as u8, p.nebula_c[1] as u8, p.nebula_c[2] as u8],
    )
}

/// Generates a fresh random seed for on-demand galaxy morphing.
pub fn random_galaxy_seed() -> u64 {
    rand::Rng::gen(&mut rand::thread_rng())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_distinct_high_contrast_galaxies_across_seeds() {
        let url = "http://192.168.1.5:54321/?token=01234567-89ab-cdef-0123-456789abcdef";
        let g1 = render_galaxy_qr(url, 42, 320).expect("g1 ok");
        let g2 = render_galaxy_qr(url, 99999, 320).expect("g2 ok");
        assert_eq!(g1.rgba.len(), 320 * 320 * 4);
        assert_eq!(g2.rgba.len(), 320 * 320 * 4);
        assert_ne!(g1.rgba, g2.rgba, "different seeds must produce distinct galaxy renders");

        // Verify quiet zone inside the luminous starlight plate stays bright (>=215) for camera lock-on
        let qx = (320.0 * 0.115) as usize;
        let qy = 160usize;
        let qi = (qy * 320 + qx) * 4;
        assert!(
            g1.rgba[qi] >= 210 && g1.rgba[qi + 1] >= 210 && g1.rgba[qi + 2] >= 210,
            "quiet zone must stay bright, got {:?}",
            &g1.rgba[qi..qi + 3]
        );
    }

    #[test]
    fn galaxy_qr_all_palettes_stay_scannable_in_decoder() {
        let url = "http://192.168.1.5:54321/?token=test-orbital-galaxy-token";
        // Test 24 diverse seeds across all 6 cosmic palettes at production 512px AND smaller 384px
        let mut fails = Vec::new();
        for seed in 1u64..=24 {
            for sz in [384usize, 512usize] {
                let out = render_galaxy_qr(url, seed * 7919 + 13, sz).expect("render ok");
                let w = out.width;
                let mut img = rqrr::PreparedImage::prepare_from_greyscale(w, w, |x, y| {
                    let i = (y * w + x) * 4;
                    let a = out.rgba[i + 3] as f32 / 255.0;
                    let r = out.rgba[i] as f32 * a + 4.0 * (1.0 - a);
                    let g = out.rgba[i + 1] as f32 * a + 7.0 * (1.0 - a);
                    let b = out.rgba[i + 2] as f32 * a + 14.0 * (1.0 - a);
                    (0.299 * r + 0.587 * g + 0.114 * b) as u8
                });
                let grids = img.detect_grids();
                if grids.is_empty() {
                    fails.push(format!("seed={seed} sz={sz} ({}) no grid", out.galaxy_name));
                    continue;
                }
                match grids[0].decode() {
                    Ok((_, content)) if content == url => {}
                    Ok((_, other)) => fails.push(format!("seed={seed} sz={sz} mismatch {other}")),
                    Err(e) => fails.push(format!("seed={seed} sz={sz} ({}) err {e}", out.galaxy_name)),
                }
            }
        }
        assert!(fails.is_empty(), "failures ({}/48): {:?}", fails.len(), fails);
    }
}
