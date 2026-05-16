/// Generates pixel-art 16x16 block textures into assets/textures/blocks/.
/// Run once with: cargo run --bin gen_textures
use image::{Rgb, RgbImage};
use std::path::Path;

fn h(x: u32, y: u32, seed: u32) -> u32 {
    let mut v = x
        .wrapping_mul(374761393)
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add(seed.wrapping_mul(1234567891));
    v ^= v >> 13;
    v = v.wrapping_mul(1274126177);
    v ^= v >> 16;
    v
}

fn save(img: RgbImage, name: &str) {
    let path = format!("assets/textures/blocks/{name}");
    img.save(Path::new(&path))
        .unwrap_or_else(|e| panic!("failed to save {path}: {e}"));
}

fn solid(r: u8, g: u8, b: u8) -> RgbImage {
    let mut img = RgbImage::new(16, 16);
    for y in 0..16u32 {
        for x in 0..16u32 {
            img.put_pixel(x, y, Rgb([r, g, b]));
        }
    }
    img
}

fn noise_tex(
    palette: &[(u8, u8, u8)],
    weights: &[u32],
    seed: u32,
) -> RgbImage {
    let total: u32 = weights.iter().sum();
    let mut img = RgbImage::new(16, 16);
    for y in 0..16u32 {
        for x in 0..16u32 {
            let v = h(x, y, seed) % total;
            let mut acc = 0u32;
            let mut idx = 0usize;
            for (i, &w) in weights.iter().enumerate() {
                acc += w;
                if v < acc {
                    idx = i;
                    break;
                }
            }
            let c = palette[idx];
            img.put_pixel(x, y, Rgb([c.0, c.1, c.2]));
        }
    }
    img
}

fn stone() -> RgbImage {
    noise_tex(
        &[(95, 95, 95), (128, 128, 128), (148, 148, 148), (165, 165, 165)],
        &[1, 5, 4, 2],
        1,
    )
}

fn dirt() -> RgbImage {
    noise_tex(
        &[(88, 54, 22), (120, 78, 44), (148, 102, 62)],
        &[2, 7, 2],
        2,
    )
}

fn grass_top() -> RgbImage {
    noise_tex(
        &[(55, 110, 25), (85, 148, 42), (110, 178, 55), (135, 205, 68)],
        &[2, 6, 3, 1],
        3,
    )
}

fn grass_side() -> RgbImage {
    let mut img = RgbImage::new(16, 16);
    for y in 0..16u32 {
        for x in 0..16u32 {
            let c = if y <= 2 {
                // solid green band (3 pixels)
                let v = h(x, y, 41 + y) % 3;
                match v {
                    0 => (80, 138, 35),
                    1 => (100, 158, 48),
                    _ => (92, 148, 40),
                }
            } else if y == 3 {
                // taper: some dirt (~25% dirt)
                if h(x, y, 42) % 4 == 0 {
                    let v = h(x, y, 2) % 11;
                    match v {
                        0 | 1 => (88, 54, 22),
                        8 | 9 | 10 => (148, 102, 62),
                        _ => (120, 78, 44),
                    }
                } else {
                    let v = h(x, y, 41 + y) % 3;
                    match v {
                        0 => (80, 138, 35),
                        1 => (100, 158, 48),
                        _ => (92, 148, 40),
                    }
                }
            } else if y == 4 {
                // taper: mostly dirt (~75% dirt)
                if h(x, y, 43) % 4 == 0 {
                    let v = h(x, y, 41 + y) % 3;
                    match v {
                        0 => (80, 138, 35),
                        1 => (100, 158, 48),
                        _ => (92, 148, 40),
                    }
                } else {
                    let v = h(x, y, 2) % 11;
                    match v {
                        0 | 1 => (88, 54, 22),
                        8 | 9 | 10 => (148, 102, 62),
                        _ => (120, 78, 44),
                    }
                }
            } else {
                // all dirt
                let v = h(x, y, 2) % 11;
                match v {
                    0 | 1 => (88, 54, 22),
                    8 | 9 | 10 => (148, 102, 62),
                    _ => (120, 78, 44),
                }
            };
            img.put_pixel(x, y, Rgb([c.0, c.1, c.2]));
        }
    }
    img
}

fn sand() -> RgbImage {
    noise_tex(
        &[(195, 170, 88), (218, 192, 108), (232, 210, 128)],
        &[2, 7, 2],
        7,
    )
}

fn planks() -> RgbImage {
    let mut img = RgbImage::new(16, 16);
    for y in 0..16u32 {
        for x in 0..16u32 {
            let seam = y == 0 || y == 8;
            // stagger vertical joints by plank row
            let plank_row = y / 8;
            let joint_x = if plank_row % 2 == 0 { 8u32 } else { 0u32 };
            let vertical_seam = x == joint_x;
            let c: (u8, u8, u8) = if seam || vertical_seam {
                (78, 50, 20)
            } else {
                let v = h(x, y, 8) % 10;
                match v {
                    0 => (95, 64, 28),
                    1 => (138, 96, 52),
                    _ => (118, 80, 38),
                }
            };
            img.put_pixel(x, y, Rgb([c.0, c.1, c.2]));
        }
    }
    img
}

fn cobblestone() -> RgbImage {
    // Stone chunk grid with dark mortar lines
    // Grid offsets alternate to look like real cobblestone
    let offsets: [(u32, u32); 4] = [(0, 0), (4, 0), (2, 4), (6, 4)];
    let widths: [u32; 4] = [4, 4, 4, 4];
    let heights: [u32; 2] = [4, 4];
    let _ = (offsets, widths, heights); // suppress unused

    let mut img = RgbImage::new(16, 16);
    let stone_shades: [(u8, u8, u8); 4] = [
        (108, 108, 108),
        (128, 128, 128),
        (98, 98, 98),
        (118, 118, 118),
    ];
    for y in 0..16u32 {
        for x in 0..16u32 {
            // Alternate row offsets for staggered pattern
            let row = y / 5;
            let x_off = if row % 2 == 1 { 4 } else { 0 };
            let col = (x + x_off) / 5;
            let lx = (x + x_off) % 5;
            let ly = y % 5;
            let is_mortar = lx == 0 || ly == 0;
            let c = if is_mortar {
                (55, 55, 55)
            } else {
                let shade_idx = h(col, row, 9) % 4;
                let base = stone_shades[shade_idx as usize];
                let noise_v = h(x, y, 91) % 12;
                let offset = noise_v as i32 - 6;
                (
                    (base.0 as i32 + offset).clamp(60, 180) as u8,
                    (base.1 as i32 + offset).clamp(60, 180) as u8,
                    (base.2 as i32 + offset).clamp(60, 180) as u8,
                )
            };
            img.put_pixel(x, y, Rgb([c.0, c.1, c.2]));
        }
    }
    img
}

fn gravel() -> RgbImage {
    noise_tex(
        &[(88, 84, 80), (112, 108, 103), (132, 128, 122), (152, 147, 140)],
        &[2, 4, 3, 2],
        10,
    )
}

fn log_top() -> RgbImage {
    let mut img = RgbImage::new(16, 16);
    let cx = 7.5f32;
    let cy = 7.5f32;
    for y in 0..16u32 {
        for x in 0..16u32 {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let c: (u8, u8, u8) = if dist < 2.0 {
                (195, 138, 58)
            } else if dist < 3.5 {
                (158, 108, 42)
            } else if dist < 4.5 {
                (95, 65, 22)
            } else if dist < 6.5 {
                (142, 92, 38)
            } else if dist < 7.2 {
                (88, 58, 18)
            } else {
                (75, 50, 15)
            };
            img.put_pixel(x, y, Rgb([c.0, c.1, c.2]));
        }
    }
    img
}

fn log_side() -> RgbImage {
    let mut img = RgbImage::new(16, 16);
    for y in 0..16u32 {
        for x in 0..16u32 {
            let stripe = (x / 4) % 2;
            let v = h(x, y, 12) % 16;
            let noise: i32 = v as i32 - 8;
            let base: (i32, i32, i32) = if stripe == 0 {
                (168, 112, 48)
            } else {
                (128, 82, 32)
            };
            let c = (
                (base.0 + noise * 2).clamp(60, 220) as u8,
                (base.1 + noise).clamp(40, 180) as u8,
                (base.2).clamp(20, 100) as u8,
            );
            img.put_pixel(x, y, Rgb([c.0, c.1, c.2]));
        }
    }
    img
}

fn leaves() -> RgbImage {
    noise_tex(
        &[(30, 75, 12), (52, 105, 22), (68, 135, 34), (85, 162, 45)],
        &[1, 4, 4, 2],
        13,
    )
}

fn snow_top() -> RgbImage {
    noise_tex(
        &[(185, 196, 210), (218, 226, 236), (238, 242, 248)],
        &[1, 6, 2],
        14,
    )
}

fn snow_side() -> RgbImage {
    let mut img = RgbImage::new(16, 16);
    for y in 0..16u32 {
        for x in 0..16u32 {
            let c = if y < 3 {
                let v = h(x, y.wrapping_add(100), 14) % 9;
                match v {
                    0 => (185, 196, 210),
                    1 | 2 => (238, 242, 248),
                    _ => (218, 226, 236),
                }
            } else {
                let v = h(x, y, 2) % 11;
                match v {
                    0 | 1 => (88, 54, 22),
                    8 | 9 | 10 => (148, 102, 62),
                    _ => (120, 78, 44),
                }
            };
            img.put_pixel(x, y, Rgb([c.0, c.1, c.2]));
        }
    }
    img
}

fn main() {
    std::fs::create_dir_all("assets/textures/blocks").unwrap();

    save(solid(255, 255, 255), "air.png");
    save(stone(), "stone.png");
    save(dirt(), "dirt.png");
    save(grass_top(), "grass_top.png");
    save(grass_side(), "grass_side.png");
    save(solid(220, 100, 0), "portal_a.png");
    save(solid(0, 100, 220), "portal_b.png");
    save(sand(), "sand.png");
    save(planks(), "planks.png");
    save(cobblestone(), "cobblestone.png");
    save(gravel(), "gravel.png");
    save(log_top(), "log_top.png");
    save(log_side(), "log_side.png");
    save(leaves(), "leaves.png");
    save(snow_top(), "snow_top.png");
    save(snow_side(), "snow_side.png");

    println!("Generated 16 textures in assets/textures/blocks/");
}
