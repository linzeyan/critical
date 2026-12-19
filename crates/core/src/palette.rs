pub type Rgba = [u8; 4];

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    [r, g, b, 0xFF]
}

pub const PAPER: Rgba = rgb(0xE6, 0xEF, 0xE1);
pub const PAPER_DEEP: Rgba = rgb(0xD9, 0xE5, 0xD3);
pub const PANEL: Rgba = rgb(0xF2, 0xF6, 0xEF);
pub const GRID: Rgba = rgb(0xB7, 0xCD, 0xB0);
pub const GRID_FAINT: Rgba = rgb(0xD3, 0xE2, 0xCD);
pub const GRAPHITE: Rgba = rgb(0x2A, 0x2E, 0x29);
pub const GRAPHITE_SOFT: Rgba = rgb(0x5E, 0x66, 0x5C);
pub const MUTED: Rgba = rgb(0x7D, 0x87, 0x7A);
pub const TENSION: Rgba = rgb(0x24, 0x57, 0xC5);
pub const COMPRESSION: Rgba = rgb(0xC9, 0x3A, 0x2B);
pub const SAFETY: Rgba = rgb(0xF0, 0x7A, 0x1A);
pub const SAFETY_DEEP: Rgba = rgb(0xD5, 0x63, 0x0B);
pub const LINK: Rgba = rgb(0x9A, 0x45, 0x08);
pub const EARTH: Rgba = rgb(0xC9, 0xD3, 0xBF);
pub const CONCRETE: Rgba = rgb(0xB9, 0xBF, 0xB4);
pub const WATER: Rgba = rgb(0xBF, 0xD9, 0xD8);
pub const WATER_LINE: Rgba = rgb(0x6F, 0x9F, 0xA3);
pub const PASS: Rgba = rgb(0x2F, 0x7D, 0x4A);
pub const MARKING: Rgba = rgb(0xB0, 0x24, 0x7E);
pub const MARKING_HALO: Rgba = [0x4F, 0x10, 0x39, 0x48];
pub const MARKING_WASH: Rgba = [0x0E, 0x03, 0x0A, 0x14];
pub const MARKING_HATCH: Rgba = [0x4F, 0x10, 0x39, 0x48];

pub const WHITE: Rgba = rgb(0xFF, 0xFF, 0xFF);
pub const SELECTION: Rgba = rgb(0xCC, 0xDB, 0xC3);

pub fn force_color(force: f64) -> Rgba {
    if force >= 0.0 { TENSION } else { COMPRESSION }
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    rgb(l(a[0], b[0]), l(a[1], b[1]), l(a[2], b[2]))
}

pub const fn with_alpha([r, g, b, _]: Rgba, a: u8) -> Rgba {
    let k = a as u32;
    [
        ((r as u32 * k + 127) / 255) as u8,
        ((g as u32 * k + 127) / 255) as u8,
        ((b as u32 * k + 127) / 255) as u8,
        a,
    ]
}

pub const HIGHLIGHT: Rgba = [0xC9, 0xB5, 0x2A, 0xB4];
pub const ROAD: Rgba = rgb(0xA9, 0xB0, 0xA5);
pub const STEEL_HSLA: Rgba = rgb(0x2F, 0x55, 0x5E);
pub const STEEL_QUENCHED: Rgba = rgb(0x5B, 0x3F, 0x66);
pub const TRAILER: Rgba = rgb(0xEE, 0xF1, 0xEA);
pub const CAB_GLASS: Rgba = rgb(0xDD, 0xEA, 0xEE);
pub const DECK_SLAB: Rgba = with_alpha(CONCRETE, 150);
pub const FORCE_TAG: Rgba = with_alpha(PANEL, 235);

pub const fn black_alpha(a: u8) -> Rgba {
    [0, 0, 0, a]
}

pub const fn white_alpha(a: u8) -> Rgba {
    [a, a, a, a]
}
