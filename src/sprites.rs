use crate::config::CatPalette;
use std::sync::OnceLock;

/// RGBA color (straight alpha, 0..=255).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba(0, 0, 0, 0);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatPose {
    Climb,
    Idle,
    Walk,
    Push,
    Sit,
    Stretch,
    Sleep,
    Happy,
    Held,
    Drop,
}

pub const CAT_W: usize = 48;
pub const CAT_H: usize = 48;

pub struct SpriteFrame {
    pub width: usize,
    pub height: usize,
    /// Straight-alpha RGBA pixels, row-major (`width * height`).
    pub pixels: Vec<Rgba>,
    /// Lowest opaque paw row (exclusive) so the renderer aligns paws flush onto `surface_y`.
    pub bottom_y: usize,
}

pub struct SpriteBank {
    pub walk: Vec<SpriteFrame>,
    pub push: Vec<SpriteFrame>,
    pub idle: Vec<SpriteFrame>,
    pub sleep: Vec<SpriteFrame>,
    pub happy: Vec<SpriteFrame>,
    pub held: Vec<SpriteFrame>,
    pub icon: SpriteFrame,
}

static SPRITE_BANK: OnceLock<SpriteBank> = OnceLock::new();

pub fn sprite_bank() -> &'static SpriteBank {
    SPRITE_BANK.get_or_init(|| SpriteBank {
        walk: vec![
            decode_png(include_bytes!("../assets/sprites/walk_0.png")),
            decode_png(include_bytes!("../assets/sprites/walk_1.png")),
            decode_png(include_bytes!("../assets/sprites/walk_2.png")),
            decode_png(include_bytes!("../assets/sprites/walk_3.png")),
            decode_png(include_bytes!("../assets/sprites/walk_4.png")),
            decode_png(include_bytes!("../assets/sprites/walk_5.png")),
        ],
        push: vec![
            decode_png(include_bytes!("../assets/sprites/push_0.png")),
            decode_png(include_bytes!("../assets/sprites/push_1.png")),
            decode_png(include_bytes!("../assets/sprites/push_2.png")),
            decode_png(include_bytes!("../assets/sprites/push_3.png")),
            decode_png(include_bytes!("../assets/sprites/push_4.png")),
            decode_png(include_bytes!("../assets/sprites/push_5.png")),
        ],
        idle: vec![
            decode_png(include_bytes!("../assets/sprites/idle_0.png")),
            decode_png(include_bytes!("../assets/sprites/idle_1.png")),
            decode_png(include_bytes!("../assets/sprites/idle_2.png")),
            decode_png(include_bytes!("../assets/sprites/idle_3.png")),
        ],
        sleep: vec![
            decode_png(include_bytes!("../assets/sprites/sleep_0.png")),
            decode_png(include_bytes!("../assets/sprites/sleep_1.png")),
            decode_png(include_bytes!("../assets/sprites/sleep_2.png")),
            decode_png(include_bytes!("../assets/sprites/sleep_3.png")),
        ],
        happy: vec![
            decode_png(include_bytes!("../assets/sprites/happy_0.png")),
            decode_png(include_bytes!("../assets/sprites/happy_1.png")),
            decode_png(include_bytes!("../assets/sprites/happy_2.png")),
            decode_png(include_bytes!("../assets/sprites/happy_3.png")),
        ],
        held: vec![
            decode_png(include_bytes!("../assets/sprites/held_0.png")),
            decode_png(include_bytes!("../assets/sprites/held_1.png")),
            decode_png(include_bytes!("../assets/sprites/held_2.png")),
            decode_png(include_bytes!("../assets/sprites/held_3.png")),
        ],
        icon: decode_png(include_bytes!("../assets/icon.png")),
    })
}

pub fn app_icon() -> &'static SpriteFrame {
    &sprite_bank().icon
}

fn decode_png(bytes: &[u8]) -> SpriteFrame {
    let mut decoder = png::Decoder::new(bytes);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("embedded sprite PNG valid");
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).expect("embedded sprite frame");
    let w = info.width as usize;
    let h = info.height as usize;

    let mut pixels = Vec::with_capacity(w * h);
    match info.color_type {
        png::ColorType::Rgba => {
            for chunk in buf[..info.buffer_size()].chunks_exact(4) {
                pixels.push(Rgba(chunk[0], chunk[1], chunk[2], chunk[3]));
            }
        }
        png::ColorType::Rgb => {
            for chunk in buf[..info.buffer_size()].chunks_exact(3) {
                pixels.push(Rgba(chunk[0], chunk[1], chunk[2], 255));
            }
        }
        _ => {
            pixels.resize(w * h, Rgba::TRANSPARENT);
        }
    }

    let mut bottom_y = h;
    for y in (0..h).rev() {
        if (0..w).any(|x| pixels[y * w + x].3 > 20) {
            bottom_y = y + 1;
            break;
        }
    }

    SpriteFrame {
        width: w,
        height: h,
        pixels,
        bottom_y,
    }
}

/// Applies optional fur-color recoloring for the 5 selectable cat palettes while preserving
/// outlines, pink ears, white chest/paws, and eyes.
#[inline]
pub fn recolor_pixel(p: Rgba, palette: CatPalette, x: usize, y: usize) -> Rgba {
    if p.3 == 0 || palette == CatPalette::OrangeTabby {
        return p;
    }
    let r = p.0 as i32;
    let g = p.1 as i32;
    let b = p.2 as i32;

    let is_orange_fur = r > b + 28 && g > b + 6 && !(r > 215 && b > 140 && g < 170);
    if !is_orange_fur {
        return p;
    }

    let lum = (r * 30 + g * 59 + b * 11) / 100;
    match palette {
        CatPalette::OrangeTabby => p,
        CatPalette::Black => {
            let v = (lum * 36 / 100).clamp(24, 96) as u8;
            Rgba(v, v, v.saturating_add(8), p.3)
        }
        CatPalette::White => {
            let v = (175 + lum * 32 / 100).clamp(195, 252) as u8;
            Rgba(v, v, v.saturating_add(3), p.3)
        }
        CatPalette::Tuxedo => {
            let v = (lum * 38 / 100).clamp(26, 94) as u8;
            Rgba(v, v, v.saturating_add(10), p.3)
        }
        CatPalette::Calico => {
            let patch = ((x / 9) + (y / 8) * 3) % 5;
            if patch == 0 || patch == 3 {
                let v = (182 + lum * 28 / 100).clamp(205, 252) as u8;
                Rgba(v, v.saturating_sub(2), v.saturating_sub(6), p.3)
            } else if patch == 2 {
                let v = (lum * 42 / 100).clamp(32, 96) as u8;
                Rgba(v.saturating_add(6), v, v.saturating_sub(4), p.3)
            } else {
                p
            }
        }
    }
}

pub fn cat_frame(pose: CatPose, frame_idx: usize) -> &'static SpriteFrame {
    let bank = sprite_bank();
    match pose {
        CatPose::Climb => &bank.happy[frame_idx % bank.happy.len()],
        CatPose::Walk => &bank.walk[frame_idx % bank.walk.len()],
        CatPose::Push => &bank.push[frame_idx % bank.push.len()],
        CatPose::Idle | CatPose::Sit => &bank.idle[frame_idx % bank.idle.len()],
        CatPose::Stretch | CatPose::Sleep => &bank.sleep[frame_idx % bank.sleep.len()],
        CatPose::Happy => &bank.happy[frame_idx % bank.happy.len()],
        CatPose::Held | CatPose::Drop => &bank.held[frame_idx % bank.held.len()],
    }
}

pub const HEART_SPRITE: [&str; 6] = [
    ".oo.oo.",
    "okkokko",
    "oklkkko",
    ".okkkko",
    "..okko.",
    "...oo..",
];

pub fn resolve_accessory_char(ch: u8) -> Rgba {
    match ch {
        b'o' => Rgba(42, 24, 22, 255),
        b'k' => Rgba(248, 72, 114, 255),
        b'l' => Rgba(255, 178, 198, 255),
        _ => Rgba::TRANSPARENT,
    }
}
