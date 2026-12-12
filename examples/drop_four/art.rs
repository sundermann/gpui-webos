//! Pixel art drawn directly into GPUI's scene. No image files or special fonts.

use gpui_webos::gpui::{Bounds, IntoElement, Pixels, Styled, canvas, fill, point, rgb, size};

use crate::game::Player;

impl Player {
    pub fn color(self) -> u32 {
        match self {
            Self::Gold => 0xffc342,
            Self::Mint => 0x4de8cc,
        }
    }

    pub fn shade(self) -> u32 {
        match self {
            Self::Gold => 0xe37b30,
            Self::Mint => 0x1397a6,
        }
    }
}

pub const DROP: &[&str] = &[
    "####..####...###..####.",
    "##.##.##.##.##.##.##.##",
    "##.##.##.##.##.##.##.##",
    "##.##.####..##.##.####.",
    "##.##.##.##.##.##.##...",
    "##.##.##.##.##.##.##...",
    "####..##.##..###..##...",
];
pub const FOUR: &[&str] = &[
    "#####..###..##.##.####.",
    "##....##.##.##.##.##.##",
    "##....##.##.##.##.##.##",
    "####..##.##.##.##.####.",
    "##....##.##.##.##.##.##",
    "##....##.##.##.##.##.##",
    "##.....###...###..##.##",
];
pub const CAT: &[&str] = &[
    "..##.........##..",
    "..#w#.......#w#..",
    "..#pp#######pp#..",
    "..#p#wwwwwww#p#..",
    ".#w#############.",
    ".####@@####@@###.",
    ".####@@####@@###.",
    ".##pp#########pp.",
    ".s#####@ww@#####.",
    "..s#####@@#####s.",
    "...ss##wwww##ss..",
    ".##s##wwwwww##s##",
    ".ss###wwwwww###ss",
    "...s##########s..",
    "....ss##sss##s...",
    ".....sss...sss...",
];
pub const BOT: &[&str] = &[
    ".......###.......",
    ".......#ws.......",
    "........s........",
    "...###########...",
    "..#wwwwwwwwwww#..",
    "..#############..",
    "##s#@@@@@@@@@#s##",
    "#ss#@@w@@@w@@#ss#",
    "#ss#@@w@@@w@@#ss#",
    ".ss#@@@@@@@@@#ss.",
    "..s###########s..",
    "...sssssssssss...",
    ".##.##wwww###.##.",
    ".ss.########s.ss.",
    "....ss#####ss....",
    ".....sss.sss.....",
];
pub const DOWN: &[&str] = &["#######", ".#####.", "..###..", "...#..."];
pub const LEFT: &[&str] = &["...#", "..##", ".###", "####", ".###", "..##", "...#"];
pub const RIGHT: &[&str] = &["#...", "##..", "###.", "####", "###.", "##..", "#..."];

/// Paint each horizontal run as one quad, sharing edges at fractional scales.
pub fn sprite(
    rows: &'static [&'static str],
    pixel: Pixels,
    color: u32,
    shade: u32,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            for (y, row) in rows.iter().enumerate() {
                let mut x = 0;
                for run in row.as_bytes().chunk_by(|a, b| a == b) {
                    let start = x;
                    x += run.len();
                    let ink = match run[0] {
                        b'#' => color,
                        b's' => shade,
                        b'w' => 0xfff7df,
                        b'p' => 0xff8573,
                        b'@' => 0x191436,
                        _ => continue,
                    };
                    let pos = bounds.origin + point(pixel * start as f32, pixel * y as f32);
                    window.paint_quad(fill(
                        Bounds::new(pos, size(pixel * run.len() as f32, pixel)),
                        rgb(ink),
                    ));
                }
            }
        },
    )
    .w(pixel * rows[0].len() as f32)
    .h(pixel * rows.len() as f32)
}

pub fn stars(unit: Pixels) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            // Fixed positions keep the sky still while the board animates.
            for i in 1..=94 {
                let x = (i * 733) % 1280;
                let y = (i * i * 41 + i * 173) % 720;
                let pos = bounds.origin + point(unit * x as f32, unit * y as f32);
                let side = unit * (2 + i % 3) as f32;
                window.paint_quad(fill(Bounds::new(pos, size(side, side)), rgb(0x484578)));
            }
            for (x, y, color) in [
                (104., 136., 0xffc342),
                (296., 222., 0xb392ff),
                (76., 472., 0x8271df),
                (302., 556., 0x4de8cc),
                (1170., 148., 0x4de8cc),
                (980., 200., 0x8271df),
                (1202., 426., 0xb392ff),
                (1014., 554., 0xffc342),
            ] {
                let pos = bounds.origin + point(unit * x, unit * y);
                for (w, h) in [(4., 20.), (14., 4.), (8., 8.)] {
                    let extent = size(unit * w, unit * h);
                    window.paint_quad(fill(
                        Bounds::new(pos - point(extent.width * 0.5, extent.height * 0.5), extent),
                        rgb(color),
                    ));
                }
            }
        },
    )
    .absolute()
    .size_full()
}
