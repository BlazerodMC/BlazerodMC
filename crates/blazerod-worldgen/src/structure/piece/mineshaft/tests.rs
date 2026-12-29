//! `vectors.txt`: the pieces which vanilla 26.4.1's own classes give a mineshaft, its two
//! kinds, by seed and chunk. `D`: their number and a digest of their lines; `F`: the lines.
//! A piece is its kind, its box, `O`, `GD`, then what else its file holds. The number
//! before them is the height of the ground which the dark wood one is raised towards.

use super::*;

fn written(piece: &Piece) -> String {
    let numbers = |bounds: &BoundingBox| {
        let all = bounds.min.iter().chain(&bounds.max);
        all.map(|v| format!(" {v}")).collect::<String>()
    };
    let PieceKind::Mineshaft { part, .. } = &piece.kind else {
        panic!("{piece:?}");
    };
    let (name, more) = match part {
        Shaft::Room { entrances } => ("room", entrances.iter().map(numbers).collect()),
        Shaft::Corridor {
            rails,
            spiders,
            sections,
            ..
        } => (
            "corridor",
            format!(" {} {} {sections}", u8::from(*rails), u8::from(*spiders)),
        ),
        Shaft::Crossing { from, two_floored } => (
            "crossing",
            format!(" {} {}", u8::from(*two_floored), from.data_2d()),
        ),
        Shaft::Stairs => ("stairs", String::new()),
    };
    let facing = piece.facing.map_or(-1, Facing::data_2d);
    let bounds = numbers(&piece.bounds);
    format!("{name}{bounds} {facing} {}{more}", piece.gen_depth)
}

#[test]
fn mineshafts_are_laid_out_as_vanilla_lays_them_out() {
    let mut checked = 0;
    for line in include_str!("vectors.txt").lines() {
        let words: Vec<&str> = line.splitn(7, ' ').collect();
        let [seed, x, z, ground] = [2, 3, 4, 5].map(|i| words[i].parse::<i64>().unwrap());
        let surface = |_, _| ground as i32;
        let dark: Option<&dyn Fn(i32, i32) -> i32> = match words[1] {
            "mineshaft" => None,
            _ => Some(&surface),
        };
        let pieces = mineshaft(seed, [x as i32, z as i32], 63, -64, dark);
        let lines: Vec<String> = pieces.iter().map(written).collect();
        let joined = lines.join(";");
        let at = format!("{} {seed} {x} {z}", words[1]);
        if words[0] == "F" {
            let expected = line.splitn(7, ' ').nth(6).unwrap();
            for (ours, theirs) in lines.iter().zip(expected.split(';')) {
                assert_eq!(ours, theirs, "{at}");
            }
            assert_eq!(joined, expected, "{at}");
        } else {
            let (count, digest) = words[6].split_once(' ').unwrap();
            assert_eq!(pieces.len(), count.parse::<usize>().unwrap(), "{at}");
            let fnv = joined.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
            });
            assert_eq!(format!("{fnv:016x}"), digest, "{at}");
        }
        checked += 1;
    }
    assert_eq!(checked, 23);
}
