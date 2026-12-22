use crate::config::CatPalette;

/// RGBA color (straight alpha, 0..=255).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub u8);

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba(0, 0, 0, 0);
}

#[derive(Debug, Clone, Copy)]
pub struct PaletteColors {
    pub outline: Rgba,
    pub primary: Rgba,
    pub secondary: Rgba, // stripes / shading
    pub highlight: Rgba, // lighter fur accent
    pub belly: Rgba,     // chest / paws / muzzle
    pub ear_inner: Rgba, // pink inner ear & nose
    pub blush: Rgba,     // rosy cheeks when happy
    pub eye: Rgba,
    pub eye_shine: Rgba,
    pub shovel_wood: Rgba,
    pub shovel_blade: Rgba,
}

impl CatPalette {
    pub fn colors(self) -> PaletteColors {
        match self {
            CatPalette::OrangeTabby => PaletteColors {
                outline: Rgba(58, 30, 16, 255),
                primary: Rgba(244, 154, 64, 255),
                secondary: Rgba(206, 102, 34, 255),
                highlight: Rgba(255, 188, 106, 255),
                belly: Rgba(255, 238, 206, 255),
                ear_inner: Rgba(248, 156, 168, 255),
                blush: Rgba(255, 134, 150, 210),
                eye: Rgba(38, 32, 28, 255),
                eye_shine: Rgba(255, 255, 255, 255),
                shovel_wood: Rgba(174, 112, 58, 255),
                shovel_blade: Rgba(210, 224, 238, 255),
            },
            CatPalette::Black => PaletteColors {
                outline: Rgba(14, 14, 22, 255),
                primary: Rgba(46, 48, 62, 255),
                secondary: Rgba(30, 32, 44, 255),
                highlight: Rgba(74, 78, 98, 255),
                belly: Rgba(68, 72, 90, 255),
                ear_inner: Rgba(204, 122, 142, 255),
                blush: Rgba(226, 112, 136, 190),
                eye: Rgba(250, 210, 68, 255),
                eye_shine: Rgba(255, 255, 255, 255),
                shovel_wood: Rgba(174, 112, 58, 255),
                shovel_blade: Rgba(210, 224, 238, 255),
            },
            CatPalette::White => PaletteColors {
                outline: Rgba(88, 96, 114, 255),
                primary: Rgba(248, 250, 254, 255),
                secondary: Rgba(220, 226, 238, 255),
                highlight: Rgba(255, 255, 255, 255),
                belly: Rgba(255, 255, 255, 255),
                ear_inner: Rgba(248, 166, 178, 255),
                blush: Rgba(255, 148, 166, 210),
                eye: Rgba(72, 162, 232, 255),
                eye_shine: Rgba(255, 255, 255, 255),
                shovel_wood: Rgba(174, 112, 58, 255),
                shovel_blade: Rgba(188, 208, 226, 255),
            },
            CatPalette::Tuxedo => PaletteColors {
                outline: Rgba(16, 16, 24, 255),
                primary: Rgba(44, 46, 58, 255),
                secondary: Rgba(28, 30, 42, 255),
                highlight: Rgba(72, 76, 94, 255),
                belly: Rgba(248, 248, 252, 255),
                ear_inner: Rgba(238, 148, 164, 255),
                blush: Rgba(248, 134, 152, 200),
                eye: Rgba(102, 214, 118, 255),
                eye_shine: Rgba(255, 255, 255, 255),
                shovel_wood: Rgba(174, 112, 58, 255),
                shovel_blade: Rgba(210, 224, 238, 255),
            },
            CatPalette::Calico => PaletteColors {
                outline: Rgba(52, 36, 26, 255),
                primary: Rgba(252, 248, 240, 255),
                secondary: Rgba(236, 134, 54, 255),
                highlight: Rgba(255, 255, 252, 255),
                belly: Rgba(62, 52, 46, 255),
                ear_inner: Rgba(248, 158, 170, 255),
                blush: Rgba(255, 142, 158, 210),
                eye: Rgba(56, 172, 98, 255),
                eye_shine: Rgba(255, 255, 255, 255),
                shovel_wood: Rgba(174, 112, 58, 255),
                shovel_blade: Rgba(210, 224, 238, 255),
            },
        }
    }
}

/// Sprite legend:
/// `.` = transparent
/// `o` = outline
/// `p` = primary fur
/// `s` = secondary fur (stripes/shading)
/// `g` = fur highlight
/// `b` = belly / paws / muzzle
/// `n` = pink inner ear / nose
/// `c` = rosy cheek blush
/// `e` = eye
/// `w` = eye shine
/// `h` = shovel handle (wood)
/// `m` = shovel blade (metal)
/// `r` = red (santa hat / parachute)
/// `d` = dark red shading
/// `f` = white fluff / trim
/// `k` = heart red-pink
/// `l` = heart light highlight
pub fn resolve_char(ch: u8, pal: &PaletteColors) -> Rgba {
    match ch {
        b'o' => pal.outline,
        b'p' => pal.primary,
        b's' => pal.secondary,
        b'g' => pal.highlight,
        b'b' => pal.belly,
        b'n' => pal.ear_inner,
        b'c' => pal.blush,
        b'e' => pal.eye,
        b'w' => pal.eye_shine,
        b'h' => pal.shovel_wood,
        b'm' => pal.shovel_blade,
        b'r' => Rgba(230, 46, 56, 255),
        b'd' => Rgba(172, 24, 34, 255),
        b'f' => Rgba(252, 254, 255, 255),
        b'k' => Rgba(248, 72, 114, 255),
        b'l' => Rgba(255, 178, 198, 255),
        _ => Rgba::TRANSPARENT,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatPose {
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

pub const CAT_W: usize = 20;
pub const CAT_H: usize = 18;

// All sprites are 20x18 and face RIGHT by default; flip horizontally when facing left.

const IDLE_0: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    ".........onpooopno..",
    ".........opgsppppo..",
    "..oo.....opwepwepo..",
    ".oppo....opppbnppo..",
    ".opoo....ooppbbppo..",
    "..opoo..oopgspppoo..",
    "..oopooopppppppppoo.",
    "...ooppppppsppppppo.",
    "....opppppppppbbppo.",
    "....opbbppppppbbpo..",
    "....obbo......obbo..",
    "....obbo......obbo..",
    "....ooo........ooo..",
    "....................",
];

const IDLE_1: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    ".........onpooopno..",
    "...oo....opgsppppo..",
    "..oppo...opwepwepo..",
    "..opoo...opppbnppo..",
    "...opoo..ooppbbppo..",
    "...oopoooopgspppoo..",
    "....oopppppppppppoo.",
    "....oppppppsppppppo.",
    "....opppppppppbbppo.",
    "....opbbppppppbbpo..",
    "....obbo......obbo..",
    "....obbo......obbo..",
    "....ooo........ooo..",
    "....................",
];

const IDLE_2: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    "....oo...onpooopno..",
    "...oppo..opgsppppo..",
    "...opoo..opwepwepo..",
    "...opoo..opppbnppo..",
    "...oopooooppbbppoo..",
    "....ooppgspppppppoo.",
    "....oppppppsppppppo.",
    "....opppppppppbbppo.",
    "....opbbppppppbbpo..",
    "....obbo......obbo..",
    "....obbo......obbo..",
    "....ooo........ooo..",
    "....................",
];

const IDLE_BLINK: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    ".........onpooopno..",
    "...oo....opgsppppo..",
    "..oppo...opooopopo..",
    "..opoo...opppbnppo..",
    "...opoo..ooppbbppo..",
    "...oopoooopgspppoo..",
    "....oopppppppppppoo.",
    "....oppppppsppppppo.",
    "....opppppppppbbppo.",
    "....opbbppppppbbpo..",
    "....obbo......obbo..",
    "....obbo......obbo..",
    "....ooo........ooo..",
    "....................",
];

// 6-frame smooth trot cycle
const WALK_0: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    ".........onpooopno..",
    "..oo.....opgsppppo..",
    ".oppo....opwepwepo..",
    "..opoo...opppbnppo..",
    "...opoo..ooppbbppo..",
    "...oopoooopgspppoo..",
    "...opppppppppppppoo.",
    "....oppppppsppppppo.",
    "...opbbpppppppbbppo.",
    "..obbo.......oobbo..",
    "..obbo........obbo..",
    "..ooo..........ooo..",
    "....................",
    "....................",
];

const WALK_1: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    "...oo....onpooopno..",
    "..oppo...opgsppppo..",
    "..opoo...opwepwepo..",
    "...opoo..opppbnppo..",
    "...oopooooppbbppoo..",
    "...oppppgspppppppoo.",
    "....oppppppsppppppo.",
    "....opbbppppppbbppo.",
    "...obbo......obbo...",
    "...obbo......obbo...",
    "...ooo........ooo...",
    "....................",
    "....................",
];

const WALK_2: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    ".........onpooopno..",
    "....oo...opgsppppo..",
    "...oppo..opwepwepo..",
    "...opoo..opppbnppo..",
    "...opoo..ooppbbppo..",
    "...oopoooopgspppoo..",
    "...opppppppppppppoo.",
    "....oppppppsppppppo.",
    "....opppbbppbbpppo..",
    ".....obbo..obbo.....",
    ".....obbo..obbo.....",
    ".....ooo....ooo.....",
    "....................",
    "....................",
];

const WALK_3: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    "...oo....onpooopno..",
    "..oppo...opgsppppo..",
    "..opoo...opwepwepo..",
    "...opoo..opppbnppo..",
    "...oopooooppbbppoo..",
    "...oppppgspppppppoo.",
    "....oppppppsppppppo.",
    "....opppbbpppbbppo..",
    "......obbo..obbo....",
    ".....obbo....obbo...",
    ".....ooo......ooo...",
    "....................",
    "....................",
];

const WALK_4: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    ".........onpooopno..",
    "..oo.....opgsppppo..",
    ".oppo....opwepwepo..",
    "..opoo...opppbnppo..",
    "...opoo..ooppbbppo..",
    "...oopoooopgspppoo..",
    "...opppppppppppppoo.",
    "....oppppppsppppppo.",
    "....opbbo..oopbbo...",
    "...obbo.......obbo..",
    "..obbo........obbo..",
    "..ooo..........ooo..",
    "....................",
    "....................",
];

const WALK_5: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    ".oo......onpooopno..",
    ".oppo....opgsppppo..",
    "..opoo...opwepwepo..",
    "...opoo..opppbnppo..",
    "...oopooooppbbppoo..",
    "...oppppgspppppppoo.",
    "....oppppppsppppppo.",
    "....opbbppppppbbppo.",
    "....obbo.....obbo...",
    "....obbo.....obbo...",
    "....ooo.......ooo...",
    "....................",
    "....................",
];

// 4-frame expressive snow-shoveling cycle!
const PUSH_0: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "....................",
    ".........oo...oo....",
    "..oo....onpooopno...",
    ".oppo...opgsppppo...",
    "..opoo..opwepwepo...",
    "...opoo.opppbnppo...",
    "...oopooooppbbppoo..",
    "...oppppgspppppbho..",
    "....oppppppspppbhmo.",
    "...opbbpppppppbhhmo.",
    "..obbo.......obbmmo.",
    "..obbo.......obmmmo.",
    "..ooo.........oooo..",
    "....................",
    "....................",
];

const PUSH_1: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    "...oo....onpooopno..",
    "..oppo...opgsppppo..",
    "..opoo...opwepwepo..",
    "...opoo..opppbnppo..",
    "...oopooooppbbppoo..",
    "...oppppgspppppbhho.",
    "....oppppppspppbhhmo",
    "....opbbppppppbbhhmo",
    "...obbo.......obmmmo",
    "...obbo.......obmmmo",
    "...ooo.........oooo.",
    "....................",
    "....................",
];

const PUSH_2: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "....................",
    "...........oo...oo..",
    "....oo....onpooopno.",
    "...oppo...opgsppppo.",
    "...opoo...opwepwepo.",
    "...opoo...opppbnppo.",
    "...oopoo.ooppbbppoo.",
    "...oppppgspppppbhhoo",
    "....oppppppspppbhhmo",
    "....opppbbppppbbhhmo",
    "....obbo......obmmmo",
    "....obbo......obmmmo",
    "....ooo........oooo.",
    "....................",
    "....................",
];

const PUSH_3: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "....................",
    "..........oo...oo...",
    "..oo.....onpooopno..",
    ".oppo....opgsppppo..",
    "..opoo...opwepwepo..",
    "...opoo..opppbnppo..",
    "...oopooooppbbppoo..",
    "...oppppgspppppbho..",
    "....oppppppspppbhmo.",
    "....opbbppppppbbhmo.",
    "...obbo.......obmmo.",
    "...obbo.......obmmo.",
    "...ooo.........ooo..",
    "....................",
    "....................",
];

// 4-frame sitting with gentle tail wag & blink
const SIT_0: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    ".......oo...oo......",
    "......onpooopno.....",
    "......opgsppppo.....",
    "......opwepwepo.....",
    "......opppbnppo.....",
    ".....oopppbbppoo....",
    "....oppgspppppppo...",
    "....oppppppppbbpo...",
    "...ooppppspppbbpo...",
    "..opoopppppppbbppo..",
    ".opoo.opppppbbpppo..",
    ".oo...opbbppbbppo...",
    "......oooooooooo....",
    "....................",
    "....................",
];

const SIT_1: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    ".......oo...oo......",
    "......onpooopno.....",
    "......opgsppppo.....",
    "......opwepwepo.....",
    "......opppbnppo.....",
    ".....oopppbbppoo....",
    "....oppgspppppppo...",
    "....oppppppppbbpo...",
    "...ooppppspppbbpo...",
    "...ooppppppppbbppo..",
    "..opooppppppbbpppo..",
    "..oo..opbbppbbppo...",
    "......oooooooooo....",
    "....................",
    "....................",
];

const SIT_2: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    ".......oo...oo......",
    "......onpooopno.....",
    "......opgsppppo.....",
    "......opooopopo.....",
    "......opppbnppo.....",
    ".....oopppbbppoo....",
    "....oppgspppppppo...",
    "....oppppppppbbpo...",
    "....oppppspppbbpo...",
    "...ooppppppppbbppo..",
    "...oooppppppbbpppo..",
    ".....oopbbppbbppo...",
    "......oooooooooo....",
    "....................",
    "....................",
];

// 3-frame cute cat stretch before sleeping
const STRETCH_0: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "....................",
    "..oo................",
    ".oppo...............",
    "..opoo..............",
    "...opoo...oo...oo...",
    "...oopoo.onpooopno..",
    "....ooppopgsppppo...",
    "....oppppopooopopo..",
    "....oppppspppbnppo..",
    "....opbboopppbbppoo.",
    "....obbo...oobbbppo.",
    "....obbo.....oooooo.",
    "....ooo.............",
    "....................",
    "....................",
];

const STRETCH_1: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "...oo...............",
    "..oppo..............",
    "..opoo..............",
    "...opoo.............",
    "...oopoo............",
    "....ooppo..oo...oo..",
    "....oppppoonpooopno.",
    "....oppppsopgsppppo.",
    "....opppppopooopopo.",
    "....opbboopppbnppoo.",
    "....obbo...ooobbbpo.",
    "....obbo......ooooo.",
    "....ooo.............",
    "....................",
    "....................",
];

// 4-frame cozy breathing sleep
const SLEEP_0: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
    ".........oo...oo....",
    ".....oooonpooopno...",
    "....oppgsppsppppo...",
    "...opppppppooopopo..",
    "...oppsppppppbnppo..",
    "...oopppppppbbbppo..",
    "....ooooooooooooo...",
    "....................",
    "....................",
];

const SLEEP_1: [&str; 18] = [
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
    ".....oooooooo..oo...",
    "....oppgsppsnpoono..",
    "...oppppppppsppppo..",
    "...oppsppppooopopo..",
    "...oopppppppbbbppo..",
    "....ooooooooooooo...",
    "....................",
    "....................",
];

// 4-frame joyful happy hop with rosy cheeks
const HAPPY_0: [&str; 18] = [
    "....................",
    "....................",
    ".......oo...oo......",
    "......onpooopno.....",
    "......opgsppppo.....",
    "......opopppopo.....",
    "......ocppbnppo.....",
    ".....oopppbbppoo....",
    "..oooopgspppppppo...",
    ".opoopppppppppppo...",
    ".oo..oppppspppppo...",
    ".....opbbppppbbpo...",
    ".....obbo....obbo...",
    ".....ooo......ooo...",
    "....................",
    "....................",
    "....................",
    "....................",
];

const HAPPY_1: [&str; 18] = [
    "....................",
    ".......oo...oo......",
    "......onpooopno.....",
    "......opgsppppo.....",
    "......opopppopo.....",
    "......ocppbnppo.....",
    ".....oopppbbppoo....",
    "...ooopgspppppppo...",
    "..opooppppppppppo...",
    "..oo.oppppspppppo...",
    ".....opbbppppbbpo...",
    "....obbo......obbo..",
    "....ooo........ooo..",
    "....................",
    "....................",
    "....................",
    "....................",
    "....................",
];

// 4-frame dangling held paws
const HELD_0: [&str; 18] = [
    "....................",
    ".......oo...oo......",
    "......onpooopno.....",
    "......opgsppppo.....",
    "......opwepwepo.....",
    "......opppbnppo.....",
    ".....oopppbbppoo....",
    "....obpoppppppbpo...",
    "....oo.oppppppo.oo..",
    ".......opgspppo.....",
    "......ooppppppoo....",
    ".....opooppppoppo...",
    ".....oo.obbo.obbo...",
    "........obbo..obbo..",
    "........ooo....ooo..",
    "....................",
    "....................",
    "....................",
];

const HELD_1: [&str; 18] = [
    "....................",
    ".......oo...oo......",
    "......onpooopno.....",
    "......opgsppppo.....",
    "......opwepwepo.....",
    "......opppbnppo.....",
    ".....oopppbbppoo....",
    ".....obpoppppbpo....",
    ".....ooopppppooo....",
    ".......opgspppo.....",
    ".......opppppoo.....",
    "......opopppoopo....",
    "......ooobboobbo....",
    ".......obbo..obbo...",
    ".......ooo....ooo...",
    "....................",
    "....................",
    "....................",
];

// 2-frame festive parachute drop
const DROP_0: [&str; 18] = [
    ".....oooooooooo.....",
    "...oorrrffffrrroo...",
    "..orrrrffffffrrrro..",
    "...ooo.o....o.ooo...",
    ".....o.oo...oo.o....",
    "......onpooopno.....",
    "......opgsppppo.....",
    "......opwepwepo.....",
    "......opppbnppo.....",
    ".....oopppbbppoo....",
    "....obpoppppppbpo...",
    "....oo.opgspppo.oo..",
    "......obbo..obbo....",
    "......ooo....ooo....",
    "....................",
    "....................",
    "....................",
    "....................",
];

const DROP_1: [&str; 18] = [
    "......oooooooooo....",
    "....oorrrffffrrroo..",
    "...orrrrffffffrrrro.",
    "....ooo.o....o.ooo..",
    "......o.oo...oo.o...",
    "......onpooopno.....",
    "......opgsppppo.....",
    "......opwepwepo.....",
    "......opppbnppo.....",
    ".....oopppbbppoo....",
    "....obpoppppppbpo...",
    "....oo.opgspppo.oo..",
    ".....obbo....obbo...",
    ".....ooo......ooo...",
    "....................",
    "....................",
    "....................",
    "....................",
];

/// Cute Santa hat overlay (10x6) anchored relative to the cat's head.
pub const SANTA_HAT: [&str; 6] = [
    ".....ooo..",
    "....orrdff",
    "...orrrdff",
    "..orrrrrdo",
    ".offfffffo",
    "..ooooooo.",
];

pub const HEART_SPRITE: [&str; 6] = [
    ".oo.oo.",
    "okkokko",
    "oklkkko",
    ".okkkko",
    "..okko.",
    "...oo..",
];

pub fn cat_frame(pose: CatPose, frame_idx: usize) -> (&'static [&'static str; 18], (i32, i32)) {
    // Returns (sprite_grid, (hat_offset_x, hat_offset_y)) in sprite coordinates (facing right).
    match pose {
        CatPose::Idle => {
            let seq = [&IDLE_0, &IDLE_1, &IDLE_2, &IDLE_1, &IDLE_0, &IDLE_BLINK];
            let i = frame_idx % seq.len();
            let hy = if i == 2 { 0 } else { -1 };
            (seq[i], (8, hy))
        }
        CatPose::Walk => {
            let seq = [&WALK_0, &WALK_1, &WALK_2, &WALK_3, &WALK_4, &WALK_5];
            let i = frame_idx % seq.len();
            let hy = if i % 2 == 1 { 0 } else { -1 };
            (seq[i], (8, hy))
        }
        CatPose::Push => {
            let seq = [&PUSH_0, &PUSH_1, &PUSH_2, &PUSH_3];
            let i = frame_idx % seq.len();
            let hx = match i {
                0 => 7,
                2 => 9,
                _ => 8,
            };
            (seq[i], (hx, 0))
        }
        CatPose::Sit => {
            let seq = [&SIT_0, &SIT_1, &SIT_0, &SIT_2];
            let i = frame_idx % seq.len();
            (seq[i], (5, -1))
        }
        CatPose::Stretch => {
            let seq = [&STRETCH_0, &STRETCH_1, &STRETCH_0];
            let i = frame_idx % seq.len();
            let hy = if i == 1 { 4 } else { 3 };
            (seq[i], (8, hy))
        }
        CatPose::Sleep => {
            let seq = [&SLEEP_0, &SLEEP_0, &SLEEP_1, &SLEEP_1];
            let i = frame_idx % seq.len();
            let hy = if i >= 2 { 6 } else { 5 };
            (seq[i], (7, hy))
        }
        CatPose::Happy => {
            let seq = [&HAPPY_0, &HAPPY_1];
            let i = frame_idx % seq.len();
            let hy = if i == 1 { -3 } else { -2 };
            (seq[i], (5, hy))
        }
        CatPose::Held => {
            let seq = [&HELD_0, &HELD_1];
            let i = frame_idx % seq.len();
            (seq[i], (5, -3))
        }
        CatPose::Drop => {
            let seq = [&DROP_0, &DROP_1];
            let i = frame_idx % seq.len();
            (seq[i], (5, 0))
        }
    }
}
