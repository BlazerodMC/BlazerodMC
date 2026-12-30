//! What a new exploration map shows before anybody has been there: the coasts, from the
//! biomes alone (`MapItem.renderBiomePreviewMap`).

use super::{PIXELS, SIDE};
use blazerod_worldgen::mth;

/// `map_color` of orange and of brown.
const ORANGE: u8 = 15;
const BROWN: u8 = 26;
/// The brightnesses of a map colour (`MapColor.Brightness`).
const LOW: u8 = 0;
const NORMAL: u8 = 1;
const HIGH: u8 = 2;
const LOWEST: u8 = 3;

/// The colours of a map of `scale` around `center`, `water` saying whether the biome of a
/// block is drawn as water (`#water_on_map_outlines`).
pub fn preview(
    center: [i32; 2],
    scale: u8,
    mut water: impl FnMut(i32, i32) -> bool,
) -> Box<[u8; PIXELS]> {
    let blocks = 1 << scale;
    let [left, top] = center.map(|c| c / blocks - (SIDE / 2) as i32);
    let mut wet = vec![false; PIXELS];
    for (at, wet) in wet.iter_mut().enumerate() {
        let [column, row] = [at % SIDE, at / SIDE].map(|n| n as i32);
        *wet = water(
            left.wrapping_add(column).wrapping_mul(blocks),
            top.wrapping_add(row).wrapping_mul(blocks),
        );
    }
    let mut colors = Box::new([0; PIXELS]);
    // The border is left blank.
    for y in 1..SIDE - 1 {
        for x in 1..SIDE - 1 {
            let at = y * SIDE + x;
            let around = [y - 1, y, y + 1]
                .into_iter()
                .flat_map(|y| [x - 1, x, x + 1].map(|x| y * SIDE + x))
                .filter(|&other| other != at && wet[other])
                .count();
            let color = if wet[at] {
                // The sea is hatched in waves, and left blank off the coasts.
                if around > 7 && y % 2 == 0 {
                    let wave = (x as i32 + (mth::sin(y as f32) * 7.0) as i32) / 8 % 5;
                    let shade = match wave {
                        0 | 4 => LOW,
                        1 | 3 => NORMAL,
                        _ => HIGH,
                    };
                    Some((ORANGE, shade))
                } else if around > 7 {
                    None
                } else if around > 5 {
                    Some((ORANGE, NORMAL))
                } else if around > 1 {
                    Some((ORANGE, LOW))
                } else {
                    Some((ORANGE, LOWEST))
                }
            } else if around > 3 {
                Some((BROWN, NORMAL))
            } else if around > 0 {
                Some((BROWN, LOWEST))
            } else {
                None
            };
            if let Some((color, shade)) = color {
                colors[at] = color << 2 | shade;
            }
        }
    }
    colors
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The preview of a map around the origin whose wet pixels are those of `wet`.
    fn drawn(wet: &[(usize, usize)]) -> Box<[u8; PIXELS]> {
        preview([0, 0], 0, |x, z| {
            let pixel = ((x + 64) as usize, (z + 64) as usize);
            wet.contains(&pixel)
        })
    }

    const AROUND: [(usize, usize); 8] = [
        (9, 9),
        (10, 9),
        (11, 9),
        (9, 10),
        (11, 10),
        (9, 11),
        (10, 11),
        (11, 11),
    ];

    #[test]
    fn a_wet_pixel_is_drawn_by_how_much_water_is_around_it() {
        let shades = [LOWEST, LOWEST, LOW, LOW, LOW, LOW, NORMAL, NORMAL];
        for (count, shade) in shades.into_iter().enumerate() {
            let mut wet = AROUND[..count].to_vec();
            wet.push((10, 10));
            let colors = drawn(&wet);
            assert_eq!(colors[10 * SIDE + 10], ORANGE << 2 | shade, "{count}");
        }
    }

    #[test]
    fn a_dry_pixel_is_brown_by_the_water_it_touches() {
        let shades = [None, Some(LOWEST), Some(LOWEST), Some(LOWEST), Some(NORMAL)];
        for (count, shade) in shades.into_iter().enumerate() {
            let colors = drawn(&AROUND[..count]);
            let expected = shade.map_or(0, |shade| BROWN << 2 | shade);
            assert_eq!(colors[10 * SIDE + 10], expected, "{count}");
        }
        assert_eq!(drawn(&AROUND)[10 * SIDE + 10], BROWN << 2 | NORMAL);
    }

    /// The open sea has waves on the even rows only, and the border of the map is blank.
    #[test]
    fn the_open_sea_is_hatched_and_the_border_left_blank() {
        let colors = preview([0, 0], 0, |_, _| true);
        for n in 0..SIDE {
            for at in [n, (SIDE - 1) * SIDE + n, n * SIDE, n * SIDE + SIDE - 1] {
                assert_eq!(colors[at], 0, "{at}");
            }
        }
        assert!((1..SIDE - 1).all(|x| colors[3 * SIDE + x] == 0));
        // Row 2: the wave is moved by the whole part of 7 sin 2, which is 6.
        let row = |x: usize| colors[2 * SIDE + x];
        let shades = [LOW, NORMAL, HIGH, NORMAL, LOW, LOW];
        for (x, shade) in [1, 2, 10, 18, 26, 34].into_iter().zip(shades) {
            assert_eq!(row(x), ORANGE << 2 | shade, "{x}");
        }
        // Row 4: 7 sin 4 is -5.3, cut to -5 and not to -6.
        assert_eq!(colors[4 * SIDE + 13], ORANGE << 2 | NORMAL);
    }

    /// The blocks asked for are those of the grid of the scale around the centre.
    #[test]
    fn the_water_is_asked_every_block_of_the_scale_around_the_centre() {
        let mut asked = Vec::new();
        preview([576, -448], 1, |x, z| {
            asked.push([x, z]);
            false
        });
        assert_eq!(asked.len(), PIXELS);
        assert_eq!(asked[0], [448, -576]);
        assert_eq!(asked[1], [450, -576]);
        assert_eq!(asked[SIDE], [448, -574]);
        assert_eq!(asked[PIXELS - 1], [702, -322]);
    }
}
