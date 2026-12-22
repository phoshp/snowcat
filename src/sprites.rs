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
    pub secondary: Rgba, // stripes / patches
    pub belly: Rgba,     // chest / paws / muzzle
    pub ear_inner: Rgba, // pink inner ear & nose
    pub eye: Rgba,
    pub eye_shine: Rgba,
    pub shovel_wood: Rgba,
    pub shovel_blade: Rgba,
}

impl CatPalette {
    pub fn colors(self) -> PaletteColors {
        match self {
            CatPalette::OrangeTabby => PaletteColors {
                outline: Rgba(64, 34, 18, 255),
                primary: Rgba(242, 152, 62, 255),
                secondary: Rgba(204, 102, 34, 255),
                belly: Rgba(255, 234, 198, 255),
                ear_inner: Rgba(246, 158, 168, 255),
                eye: Rgba(42, 36, 32, 255),
                eye_shine: Rgba(255, 255, 255, 255),
                shovel_wood: Rgba(168, 108, 56, 255),
                shovel_blade: Rgba(198, 212, 224, 255),
            },
            CatPalette::Black => PaletteColors {
                outline: Rgba(16, 16, 24, 255),
                primary: Rgba(44, 46, 58, 255),
                secondary: Rgba(30, 32, 42, 255),
                belly: Rgba(66, 68, 84, 255),
                ear_inner: Rgba(196, 118, 134, 255),
                eye: Rgba(248, 206, 64, 255),
                eye_shine: Rgba(255, 255, 255, 255),
                shovel_wood: Rgba(168, 108, 56, 255),
                shovel_blade: Rgba(198, 212, 224, 255),
            },
            CatPalette::White => PaletteColors {
                outline: Rgba(92, 98, 112, 255),
                primary: Rgba(248, 248, 252, 255),
                secondary: Rgba(222, 226, 236, 255),
                belly: Rgba(255, 255, 255, 255),
                ear_inner: Rgba(248, 166, 178, 255),
                eye: Rgba(74, 158, 224, 255),
                eye_shine: Rgba(255, 255, 255, 255),
                shovel_wood: Rgba(168, 108, 56, 255),
                shovel_blade: Rgba(184, 202, 218, 255),
            },
            CatPalette::Tuxedo => PaletteColors {
                outline: Rgba(18, 18, 26, 255),
                primary: Rgba(44, 46, 58, 255),
                secondary: Rgba(30, 32, 42, 255),
                belly: Rgba(246, 246, 250, 255),
                ear_inner: Rgba(236, 148, 162, 255),
                eye: Rgba(106, 208, 112, 255),
                eye_shine: Rgba(255, 255, 255, 255),
                shovel_wood: Rgba(168, 108, 56, 255),
                shovel_blade: Rgba(198, 212, 224, 255),
            },
            CatPalette::Calico => PaletteColors {
                outline: Rgba(54, 38, 28, 255),
                primary: Rgba(250, 246, 238, 255),
                secondary: Rgba(232, 132, 54, 255),
                belly: Rgba(64, 54, 48, 255),
                ear_inner: Rgba(246, 158, 168, 255),
                eye: Rgba(58, 164, 96, 255),
                eye_shine: Rgba(255, 255, 255, 255),
                shovel_wood: Rgba(168, 108, 56, 255),
                shovel_blade: Rgba(198, 212, 224, 255),
            },
        }
    }
}

/// Sprite legend:
/// `.` = transparent
/// `o` = outline
/// `p` = primary fur
/// `s` = secondary fur (stripes/patches)
/// `b` = belly / paws / muzzle
/// `n` = pink inner ear / nose
/// `e` = eye
/// `w` = eye shine / white highlight
/// `h` = shovel handle (wood)
/// `m` = shovel blade (metal)
/// `r` = santa hat red
/// `d` = santa hat dark red
/// `f` = santa hat fluffy white trim/pom
pub fn resolve_char(ch: u8, pal: &PaletteColors) -> Rgba {
    match ch {
        b'o' => pal.outline,
        b'p' => pal.primary,
        b's' => pal.secondary,
        b'b' => pal.belly,
        b'n' => pal.ear_inner,
        b'e' => pal.eye,
        b'w' => pal.eye_shine,
        b'h' => pal.shovel_wood,
        b'm' => pal.shovel_blade,
        b'r' => Rgba(226, 44, 52, 255),
        b'd' => Rgba(168, 24, 32, 255),
        b'f' => Rgba(252, 252, 255, 255),
        b'k' => Rgba(246, 76, 114, 255), // heart pink/red
        b'l' => Rgba(255, 168, 188, 255), // heart highlight
        _ => Rgba::TRANSPARENT,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatPose {
    Idle,
    Walk,
    Push,
    Sit,
    Sleep,
    Happy,
    Held,
    Drop,
}

pub const CAT_W: usize = 16;
pub const CAT_H: usize = 16;

// All sprites face RIGHT by default; flip horizontally when facing left.
const IDLE_0: [&str; 16] = [
    "................",
    "................",
    "................",
    "........oo..oo..",
    ".......onpoopno.",
    ".......opsppppo.",
    "..oo...opeppepo.",
    ".oppo..oppbbnpo.",
    ".opoo.ooopbbppo.",
    "..opoopspppppo..",
    "..oopppppppppoo.",
    "...oppppspppppo.",
    "...opbbppppbbpo.",
    "...obbo....obbo.",
    "...ooo......ooo.",
    "................",
];

const IDLE_1: [&str; 16] = [
    "................",
    "................",
    "................",
    "........oo..oo..",
    ".......onpoopno.",
    ".......opsppppo.",
    "...oo..opoopopo.",
    "..oppo.oppbbnpo.",
    "..opooooopbbppo.",
    "...opopspppppo..",
    "..oopppppppppoo.",
    "...oppppspppppo.",
    "...opbbppppbbpo.",
    "...obbo....obbo.",
    "...ooo......ooo.",
    "................",
];

const WALK_0: [&str; 16] = [
    "................",
    "................",
    "................",
    "........oo..oo..",
    ".......onpoopno.",
    "..oo...opsppppo.",
    ".oppo..opeppepo.",
    "..opoo.oppbbnpo.",
    "...opoooopbbppo.",
    "..ooppsppppppo..",
    "..oppppppppppoo.",
    "...oppppspppppo.",
    "..opbbo..oopbbo.",
    "..obbo.....obbo.",
    "..ooo.......ooo.",
    "................",
];

const WALK_1: [&str; 16] = [
    "................",
    "................",
    "................",
    "................",
    "........oo..oo..",
    "...oo..onpoopno.",
    "..oppo.opsppppo.",
    "..opoo.opeppepo.",
    "...opoooppbbnpo.",
    "..ooppspppbbppo.",
    "..oppppppppppoo.",
    "...oppppspppppo.",
    "...opbbo..opbbo.",
    "....obbo..obbo..",
    "....ooo....ooo..",
    "................",
];

const WALK_2: [&str; 16] = [
    "................",
    "................",
    "................",
    "........oo..oo..",
    ".......onpoopno.",
    ".oo....opsppppo.",
    ".oppo..opeppepo.",
    "..opoo.oppbbnpo.",
    "...opoooopbbppo.",
    "..ooppsppppppo..",
    "..oppppppppppoo.",
    "...oppppspppppo.",
    "....opbboopbbo..",
    "...obbo....obbo.",
    "...ooo......ooo.",
    "................",
];

const WALK_3: [&str; 16] = [
    "................",
    "................",
    "................",
    "................",
    "........oo..oo..",
    "..oo...onpoopno.",
    ".oppo..opsppppo.",
    "..opoo.opeppepo.",
    "...opoooppbbnpo.",
    "..ooppspppbbppo.",
    "..oppppppppppoo.",
    "...oppppspppppo.",
    "...opbbo..opbbo.",
    "...obbo....obbo.",
    "...ooo......ooo.",
    "................",
];

// Pushing snow with little pixel shovel in front!
const PUSH_0: [&str; 16] = [
    "................",
    "................",
    "................",
    "................",
    ".......oo..oo...",
    "..oo..onpoopno..",
    ".oppo.opsppppo..",
    "..opooopeppepo..",
    "...oopopppbnpo..",
    "..ooppspppbppoo.",
    "..opppppppbbhmo.",
    "...oppppsppphmo.",
    "..opbbo..opbhmo.",
    "..obbo....obmmo.",
    "..ooo......ooo..",
    "................",
];

const PUSH_1: [&str; 16] = [
    "................",
    "................",
    "................",
    "................",
    "........oo..oo..",
    "...oo..onpoopno.",
    "..oppo.opsppppo.",
    "...opooopeppepo.",
    "...oopopppbnpo..",
    "..ooppspppbppoo.",
    "..opppppppbbhhmo",
    "...oppppsppphhmo",
    "...opbbo..opbhmo",
    "...obbo....obmmo",
    "...ooo......ooo.",
    "................",
];

const SIT_0: [&str; 16] = [
    "................",
    "................",
    "................",
    "......oo..oo....",
    ".....onpoopno...",
    ".....opsppppo...",
    ".....opeppepo...",
    ".....oppbbnpo...",
    "....ooppbbppoo..",
    "...oppspppppppo.",
    "...opppppppbbpo.",
    "..ooppppsppbbpo.",
    ".opoopppppbbppo.",
    ".oo..opbbpbbpo..",
    ".....oooooooo...",
    "................",
];

const SIT_1: [&str; 16] = [
    "................",
    "................",
    "................",
    "......oo..oo....",
    ".....onpoopno...",
    ".....opsppppo...",
    ".....opoopopo...",
    ".....oppbbnpo...",
    "....ooppbbppoo..",
    "...oppspppppppo.",
    "...opppppppbbpo.",
    "..ooppppsppbbpo.",
    "..ooopppppbbppo.",
    "...ooopbbpbbpo..",
    ".....oooooooo...",
    "................",
];

const SLEEP_0: [&str; 16] = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    ".......oo..oo...",
    "....oooonpoopno.",
    "...oppspppspppo.",
    "..oppppppopoopo.",
    "..oppsppppbbnpo.",
    "..oopppppbbbppo.",
    "...ooooooooooo..",
    "................",
];

const SLEEP_1: [&str; 16] = [
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "................",
    "....ooooooo..oo.",
    "...oppspppnpoono",
    "..opppppppspppo.",
    "..oppspppopoopo.",
    "..oopppppbbbppo.",
    "...ooooooooooo..",
    "................",
];

const HAPPY_0: [&str; 16] = [
    "................",
    "................",
    "......oo..oo....",
    ".....onpoopno...",
    ".....opsppppo...",
    ".....opoppopo...",
    ".....opnbbnpo...",
    "....ooppbbppoo..",
    "..oooppsppppppo.",
    ".opoopppppppppo.",
    ".oo..oppppspppo.",
    ".....opbbppbbpo.",
    ".....obbo..obbo.",
    ".....ooo....ooo.",
    "................",
    "................",
];

const HAPPY_1: [&str; 16] = [
    "................",
    "................",
    "................",
    "......oo..oo....",
    ".....onpoopno...",
    ".....opsppppo...",
    ".....opoppopo...",
    ".....opnbbnpo...",
    "...oooppbbppoo..",
    "..opooppspppppo.",
    "..oo.oppppppppo.",
    ".....oppppspppo.",
    ".....opbbppbbpo.",
    ".....obbo..obbo.",
    ".....ooo....ooo.",
    "................",
];

const HELD_0: [&str; 16] = [
    "................",
    "......oo..oo....",
    ".....onpoopno...",
    ".....opsppppo...",
    ".....opeppepo...",
    ".....oppbbnpo...",
    "....ooppbbppoo..",
    "...obpopppppbpo.",
    "...oo.opppppo.o.",
    "......opspppo...",
    ".....oopppppoo..",
    "....opoopppoppo.",
    "....oo.obboobbo.",
    ".......ooo..ooo.",
    "................",
    "................",
];

const HELD_1: [&str; 16] = [
    "................",
    "......oo..oo....",
    ".....onpoopno...",
    ".....opsppppo...",
    ".....opeppepo...",
    ".....oppbbnpo...",
    "....ooppbbppoo..",
    "....obpoppppbpo.",
    "....ooopppppoo..",
    "......opspppo...",
    "......opppppoo..",
    ".....opopppoopo.",
    ".....ooobboobbo.",
    ".......ooo..ooo.",
    "................",
    "................",
];

const DROP_0: [&str; 16] = [
    "....oooooooo....",
    "..oorrrffrrroo..",
    ".orrrffffffrrro.",
    "..oo.o....o.oo..",
    "....o.oo..oo.o..",
    ".....onpoopno...",
    ".....opsppppo...",
    ".....opeppepo...",
    ".....oppbbnpo...",
    "....ooppbbppoo..",
    "...obpopppppbpo.",
    "...oo.oppsppo.o.",
    ".....obbo.obbo..",
    ".....ooo...ooo..",
    "................",
    "................",
];

/// Cute Santa hat overlay (9x6) anchored relative to the cat's head.
pub const SANTA_HAT: [&str; 6] = [
    "....ooo..",
    "...orrdff",
    "..orrrdff",
    ".orrrrrdo",
    "offfffffo",
    ".ooooooo.",
];

pub const HEART_SPRITE: [&str; 6] = [
    ".oo.oo.",
    "okkokko",
    "oklkkko",
    ".okkkko",
    "..okko.",
    "...oo..",
];

pub fn cat_frame(pose: CatPose, frame_idx: usize) -> (&'static [&'static str; 16], (i32, i32)) {
    // Returns (sprite_grid, (hat_offset_x, hat_offset_y)) in sprite coordinates (facing right).
    match pose {
        CatPose::Idle => {
            let f = if frame_idx % 8 == 7 { &IDLE_1 } else { &IDLE_0 };
            (f, (6, -1))
        }
        CatPose::Walk => {
            let frames = [&WALK_0, &WALK_1, &WALK_2, &WALK_3];
            let i = frame_idx % 4;
            let y_bob = if i == 1 || i == 3 { 0 } else { -1 };
            (frames[i], (6, y_bob))
        }
        CatPose::Push => {
            let f = if frame_idx % 2 == 0 { &PUSH_0 } else { &PUSH_1 };
            (f, (6, 0))
        }
        CatPose::Sit => {
            let f = if frame_idx % 10 == 9 { &SIT_1 } else { &SIT_0 };
            (f, (4, -1))
        }
        CatPose::Sleep => {
            let f = if frame_idx % 2 == 0 { &SLEEP_0 } else { &SLEEP_1 };
            (f, (6, 4))
        }
        CatPose::Happy => {
            let f = if frame_idx % 2 == 0 { &HAPPY_0 } else { &HAPPY_1 };
            let y = if frame_idx % 2 == 0 { -2 } else { -1 };
            (f, (4, y))
        }
        CatPose::Held => {
            let f = if frame_idx % 2 == 0 { &HELD_0 } else { &HELD_1 };
            (f, (4, -3))
        }
        CatPose::Drop => (&DROP_0, (4, 0)),
    }
}
