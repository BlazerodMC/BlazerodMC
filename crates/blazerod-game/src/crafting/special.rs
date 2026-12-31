//! The recipes which read the components of their inputs (`RepairItemRecipe`, `DyeRecipe`,
//! `BookCloningRecipe`, `BannerDuplicateRecipe`, `ShieldDecorationRecipe`, `DecoratedPotRecipe`,
//! `MapExtendingRecipe`, `FireworkRocketRecipe`, `FireworkStarRecipe`,
//! `FireworkStarFadeRecipe`).

use blazerod_data::Item;
use blazerod_data::recipes::{CraftingRecipe, Output, Pattern};
use blazerod_nbt::{Compound, Tag};

use super::{CELLS, Grid, Made, SIDE, accepts, stack};
use crate::inventory::Stack;
use crate::player::codec_int;
use crate::sign::COLORS;

/// The colour of each dye on a texture, by its number (`CommonColors.TEXTURE_TINT_COLORS`).
const TINTS: [i32; 16] = [
    -393_218,
    -425_955,
    -3_715_395,
    -12_930_086,
    -75_715,
    -8_337_633,
    -816_214,
    -12_103_854,
    -6_447_721,
    -15_295_332,
    -7_785_800,
    -12_827_478,
    -8_170_446,
    -10_585_066,
    -5_231_066,
    -14_869_215,
];
/// The colour of a firework for each dye, by its number
/// (`FireworkExplosion.DEFAULT_COLOR_TINTS`).
const FIREWORK_TINTS: [i32; 16] = [
    15_790_320, 15_435_844, 12_801_229, 6_719_955, 14_602_026, 4_312_372, 14_188_952, 4_408_131,
    11_250_603, 2_651_799, 8_073_150, 2_437_522, 5_320_730, 3_887_386, 11_743_532, 1_973_019,
];
/// The shapes a star may be given, in the order of `Pattern::Star`; without one, the first.
const SHAPES: [&str; 5] = ["small_ball", "large_ball", "star", "creeper", "burst"];
/// The most fuel a rocket takes.
const MOST_FUEL: u8 = 3;
/// The enchantments of the tag `curse`.
const CURSES: [&str; 2] = ["minecraft:binding_curse", "minecraft:vanishing_curse"];
/// The oldest writing which is still copied: a copy of a copy is not.
const COPIED_UP_TO: i32 = 1;
/// The most patterns of a banner which is copied.
const MOST_PATTERNS: usize = 6;
/// The scale of the widest map.
const WIDEST: u8 = 4;

/// What a special recipe makes of what it copies.
#[derive(Debug, Clone, Copy)]
pub(super) enum Change<'a> {
    /// Nothing: an ordinary recipe.
    None,
    /// The colour of these dyes, mixed with the one it has.
    Dye([Option<u8>; CELLS]),
    /// The writing of a book, one generation further.
    Copy,
    /// The stack as it is.
    Banner,
    /// The patterns and the colour of this banner.
    Shield(&'a Stack),
    /// The back, left, right and front.
    Pot([&'a Stack; 4]),
    /// The second of the two worn items.
    Repair(&'a Stack),
    /// A map to be drawn again when it is taken (`MapPostProcessing.SCALE`).
    Scale,
    /// A rocket of this flight, with the blasts of these stars.
    Rocket(u8, [Option<&'a Stack>; CELLS]),
    Star {
        dyes: [Option<u8>; CELLS],
        shape: &'static str,
        trail: bool,
        twinkle: bool,
    },
    /// The colours a star fades to.
    Fade([Option<u8>; CELLS]),
}

impl Made<'_> {
    /// The result of a special recipe.
    pub(super) fn changed(&self) -> Stack {
        let components = self
            .source
            .and_then(|source| source.kind.raw.get("components"));
        let components = match self.change {
            // Nothing of the two passes but what is worked out below.
            Change::Repair(_) => None,
            _ => components,
        };
        let made = stack(self.item, self.count, components);
        let made = match (self.change, self.source) {
            (Change::Dye(dyes), Some(source)) => dyed(made, source, dyes),
            (Change::Copy, _) => copied(made),
            (Change::Shield(banner), _) => decorated(made, banner),
            (Change::Pot(sides), _) => potted(made, sides),
            (Change::Repair(second), Some(first)) => repaired(made, first, second),
            (Change::Scale, _) => made.with_component("map_post_processing", Some(Tag::Int(1))),
            (Change::Rocket(flight, stars), _) => rocket(made, flight, stars),
            (
                Change::Star {
                    dyes,
                    shape,
                    trail,
                    twinkle,
                },
                _,
            ) => star(made, dyes, shape, trail, twinkle),
            (Change::Fade(dyes), _) => faded(made, dyes),
            _ => made,
        };
        for input in self.copied() {
            made.kind.charge_as(&input.kind);
        }
        made
    }

    /// The inputs whose components pass to the result.
    fn copied(&self) -> impl Iterator<Item = &Stack> {
        let many = match self.change {
            Change::Pot(sides) => std::array::from_fn(|at| sides.get(at).copied()),
            Change::Rocket(_, stars) => stars,
            _ => [None; CELLS],
        };
        self.source.into_iter().chain(many.into_iter().flatten())
    }

    /// The weight of what [`Self::changed`] copies.
    pub(super) fn weight(&self) -> usize {
        match self.change {
            Change::None => 0,
            _ => self.copied().map(|input| input.kind.weight).sum(),
        }
    }
}

/// `None` if the special recipe does not match, or if it is not one.
pub(super) fn matches<'a>(recipe: &CraftingRecipe, grid: &Grid<'a>) -> Option<Made<'a>> {
    let output = recipe.output;
    let made = |source: &'a Stack, change| {
        let output = output?;
        Some(Made {
            item: output.item.unwrap_or(source.kind.item),
            count: i32::from(output.count),
            source: Some(source),
            potion_only: false,
            change,
            keeps: None,
        })
    };
    let pair = || {
        let mut stacks = grid.stacks();
        (grid.count == 2).then(|| Some((stacks.next()?, stacks.next()?)))?
    };
    match recipe.pattern {
        Pattern::Repair => {
            let (first, second) = pair()?;
            let worn = |stack: &Stack| stack.count == 1 && stack.wear().is_some();
            let same = first.kind.item == second.kind.item;
            (same && worn(first) && worn(second)).then_some(Made {
                item: first.kind.item,
                count: 1,
                source: Some(first),
                potion_only: false,
                change: Change::Repair(second),
                keeps: None,
            })
        }
        Pattern::Dye { target, dye } => {
            let mut dyed = None;
            let mut dyes = [None; CELLS];
            let mut used = 0;
            for stack in grid.stacks() {
                if accepts(target, stack.kind.item) {
                    if dyed.replace(stack).is_some() {
                        return None;
                    }
                } else if accepts(dye, stack.kind.item) {
                    dyes[used] = Some(dye_of(stack)?);
                    used += 1;
                } else {
                    return None;
                }
            }
            (used > 0).then(|| made(dyed?, Change::Dye(dyes)))?
        }
        Pattern::CloneBook { source, material } => {
            let mut book = None;
            let mut materials = 0;
            for stack in grid.stacks() {
                if accepts(source, stack.kind.item) {
                    if generation(stack)? > COPIED_UP_TO || book.replace(stack).is_some() {
                        return None;
                    }
                } else if accepts(material, stack.kind.item) {
                    materials += 1;
                } else {
                    return None;
                }
            }
            let book = book?;
            let copy = made(book, Change::Copy)?;
            (materials > 0).then_some(Made {
                count: copy.count + materials - 1,
                keeps: Some(book),
                ..copy
            })
        }
        Pattern::CopyBanner { banner } => {
            let (first, second) = pair()?;
            if !accepts(banner, first.kind.item) || !accepts(banner, second.kind.item) {
                return None;
            }
            let (patterned, blank) = match patterns(first) {
                0 => (second, first),
                _ => (first, second),
            };
            if patterns(blank) > 0 || !(1..=MOST_PATTERNS).contains(&patterns(patterned)) {
                return None;
            }
            Some(Made {
                keeps: Some(patterned),
                ..made(patterned, Change::Banner)?
            })
        }
        Pattern::DecorateShield { banner, target } => {
            let (first, second) = pair()?;
            let (flag, shield) = match accepts(banner, first.kind.item) {
                true => (first, second),
                false => (second, first),
            };
            let fits = accepts(banner, flag.kind.item) && accepts(target, shield.kind.item);
            (fits && patterns(shield) == 0).then(|| made(shield, Change::Shield(flag)))?
        }
        Pattern::Pot(wanted) => {
            if grid.size != (SIDE, SIDE) || grid.count != 4 {
                return None;
            }
            let side =
                |at: usize, wanted| grid.cells[at].filter(|stack| accepts(wanted, stack.kind.item));
            let [back, left, right, front] = wanted;
            let sides = [
                side(1, back)?,
                side(3, left)?,
                side(5, right)?,
                side(7, front)?,
            ];
            from_nothing(output?, Change::Pot(sides))
        }
        Pattern::ExtendMap { map, material } => {
            let ringed = grid.cells.iter().enumerate().all(|(at, stack)| {
                let wanted = if at == CELLS / 2 { map } else { material };
                stack.is_some_and(|stack| accepts(wanted, stack.kind.item))
            });
            if grid.size != (SIDE, SIDE) || !ringed {
                return None;
            }
            let drawn = grid.stacks().find(|stack| stack.kind.map.is_some())?;
            let known = grid.maps.iter().find(|map| Some(map.id) == drawn.kind.map);
            (known?.scale < WIDEST).then(|| made(drawn, Change::Scale))?
        }
        Pattern::Rocket { shell, fuel, star } => {
            let (mut shells, mut flight) = (0, 0);
            let mut stars = [None; CELLS];
            for (at, stack) in grid.stacks().enumerate() {
                let item = stack.kind.item;
                if accepts(shell, item) {
                    shells += 1;
                } else if accepts(fuel, item) {
                    flight += 1;
                } else if accepts(star, item) {
                    stars[at] = Some(stack);
                } else {
                    return None;
                }
            }
            if shells != 1 || !(1..=MOST_FUEL).contains(&flight) {
                return None;
            }
            from_nothing(output?, Change::Rocket(flight, stars))
        }
        Pattern::Star {
            dye,
            fuel,
            trail,
            twinkle,
            shapes,
        } => {
            let (mut dyes, mut used) = ([None; CELLS], 0);
            let (mut fuels, mut trails, mut twinkles, mut shaped) = (0, 0, 0, 0);
            let mut shape = SHAPES[0];
            for stack in grid.stacks() {
                let item = stack.kind.item;
                if accepts(twinkle, item) {
                    twinkles += 1;
                } else if accepts(trail, item) {
                    trails += 1;
                } else if accepts(fuel, item) {
                    fuels += 1;
                } else if let Some(color) = dye_of(stack).filter(|_| accepts(dye, item)) {
                    dyes[used] = Some(color);
                    used += 1;
                } else {
                    let at = shapes.iter().position(|wanted| accepts(wanted, item))?;
                    shape = SHAPES[at + 1];
                    shaped += 1;
                }
            }
            if fuels != 1 || used == 0 || twinkles > 1 || trails > 1 || shaped > 1 {
                return None;
            }
            let change = Change::Star {
                dyes,
                shape,
                trail: trails > 0,
                twinkle: twinkles > 0,
            };
            from_nothing(output?, change)
        }
        Pattern::StarFade { dye, target } => {
            let (mut dyes, mut used) = ([None; CELLS], 0);
            let mut faded = None;
            for stack in grid.stacks() {
                let item = stack.kind.item;
                if let Some(color) = dye_of(stack).filter(|_| accepts(dye, item)) {
                    dyes[used] = Some(color);
                    used += 1;
                } else if !accepts(target, item) || faded.replace(stack).is_some() {
                    return None;
                }
            }
            (used > 0).then(|| made(faded?, Change::Fade(dyes)))?
        }
        _ => None,
    }
}

/// A result which takes nothing of one input in particular.
fn from_nothing<'a>(output: Output, change: Change<'a>) -> Option<Made<'a>> {
    Some(Made {
        item: output.item?,
        count: i32::from(output.count),
        source: None,
        potion_only: false,
        change,
        keeps: None,
    })
}

/// The colour of the `dye` of a stack: its own, else that of its item, which its name tells.
pub(crate) fn dye_of(stack: &Stack) -> Option<u8> {
    let name = match stack.patch("dye") {
        Some(Some(Tag::String(color))) => color.to_string_lossy(),
        Some(_) => return None,
        None => {
            let name = stack.kind.item.name().strip_suffix("_dye")?;
            name.trim_start_matches("minecraft:").to_owned()
        }
    };
    let at = COLORS.iter().position(|&color| color == name)?;
    u8::try_from(at).ok()
}

/// The generation of a written book, 0 for the original; `None` without a writing.
fn generation(stack: &Stack) -> Option<i32> {
    let Some(Tag::Compound(book)) = stack.component("written_book_content") else {
        return None;
    };
    Some(book.get("generation").and_then(codec_int).unwrap_or(0))
}

/// How many patterns a banner or a shield shows.
fn patterns(stack: &Stack) -> usize {
    match stack.component("banner_patterns") {
        Some(Tag::List(layers)) => layers.len(),
        _ => 0,
    }
}

/// `DyedItemColor.applyDyes`: the mean of the colours, brought back to the mean of their
/// brightest channels.
pub(crate) fn dyed(made: Stack, source: &Stack, dyes: [Option<u8>; CELLS]) -> Stack {
    let channels = |color: i32| [16, 8, 0].map(|shift| (color >> shift) & 0xFF);
    let old = source.component("dyed_color").and_then(codec_int);
    let dyes = dyes.into_iter().flatten();
    let colors = old
        .into_iter()
        .chain(dyes.map(|dye| TINTS[usize::from(dye)]));
    let (mut total, mut brightest, mut count) = ([0; 3], 0, 0);
    for color in colors {
        let color = channels(color);
        brightest += color.into_iter().max().unwrap_or(0);
        for (total, channel) in total.iter_mut().zip(color) {
            *total += channel;
        }
        count += 1;
    }
    let mean = total.map(|total| total / count);
    let wanted = brightest as f32 / count as f32;
    let reached = mean.into_iter().max().unwrap_or(0) as f32;
    let [red, green, blue] = mean.map(|channel| (channel as f32 * wanted / reached) as i32);
    let color = red << 16 | green << 8 | blue;
    made.with_component("dyed_color", Some(Tag::Int(color)))
}

fn copied(made: Stack) -> Stack {
    let Some(Tag::Compound(book)) = made.component("written_book_content") else {
        return made;
    };
    let generation = book.get("generation").and_then(codec_int).unwrap_or(0);
    let mut book = book.clone();
    book.insert("generation", Tag::Int(generation + 1));
    made.with_component("written_book_content", Some(Tag::Compound(book)))
}

fn decorated(made: Stack, banner: &Stack) -> Stack {
    let layers = (patterns(banner) > 0)
        .then(|| banner.component("banner_patterns").cloned())
        .flatten();
    let color = banner.kind.item.name().trim_start_matches("minecraft:");
    let color = color.trim_end_matches("_banner");
    made.with_component("banner_patterns", layers)
        .with_component("base_color", Some(Tag::String(color.into())))
}

/// Each side keeps the components of what it was made of. Four bare bricks are the pot's own.
fn potted(made: Stack, sides: [&Stack; 4]) -> Stack {
    let bare =
        |side: &Stack| side.kind.item == Item::BRICK && side.kind.raw.get("components").is_none();
    if sides.into_iter().all(bare) {
        return made;
    }
    let mut decorations = Compound::new();
    for (name, side) in ["back", "left", "right", "front"].into_iter().zip(sides) {
        let mut entry = Compound::new();
        entry.insert("id", Tag::String(side.kind.item.name().into()));
        if let Some(components) = side.kind.raw.get("components") {
            entry.insert("components", components.clone());
        }
        decorations.insert(name, Tag::Compound(entry));
    }
    made.with_component("pot_decorations", Some(Tag::Compound(decorations)))
}

/// What is left of the two, and a twentieth of the whole, with the curses of both.
fn repaired(made: Stack, first: &Stack, second: &Stack) -> Stack {
    let (Some((spent, most)), Some((other_spent, other_most))) = (first.wear(), second.wear())
    else {
        return made;
    };
    let whole = most.max(other_most);
    let left = (most - spent)
        .saturating_add(other_most - other_spent)
        .saturating_add(whole.saturating_mul(5) / 100);
    let damage = whole.saturating_sub(left).max(0);
    let own = i32::from(made.kind.item.defaults().max_damage);
    let mut made = made;
    if whole != own {
        made = made.with_component("max_damage", Some(Tag::Int(whole)));
    }
    // An item which does not wear out of itself has no `damage` unless it is written.
    if damage > 0 || own == 0 {
        made = made.damaged(damage);
    }
    let mut curses = Compound::new();
    for curse in CURSES {
        let of = |stack: &Stack| level(stack, curse);
        if let Some(level) = of(first).max(of(second)) {
            curses.insert(curse, Tag::Int(level));
        }
    }
    if !curses.is_empty() {
        made = made.with_component("enchantments", Some(Tag::Compound(curses)));
    }
    made
}

/// The list of the colours of `dyes` on a firework.
fn colors(dyes: [Option<u8>; CELLS]) -> Tag {
    let tint = |dye: u8| Tag::Int(FIREWORK_TINTS[usize::from(dye)]);
    Tag::List(dyes.into_iter().flatten().map(tint).collect())
}

/// The fireworks of a rocket; one of a flight of 1 without blasts is the item's own.
fn rocket(made: Stack, flight: u8, stars: [Option<&Stack>; CELLS]) -> Stack {
    let blasts: Vec<Tag> = stars
        .into_iter()
        .flatten()
        .filter_map(|star| star.component("firework_explosion").cloned())
        .collect();
    if flight == 1 && blasts.is_empty() {
        return made;
    }
    let mut fireworks = Compound::new();
    fireworks.insert("flight_duration", Tag::Byte(flight as i8));
    if !blasts.is_empty() {
        fireworks.insert("explosions", Tag::List(blasts));
    }
    made.with_component("fireworks", Some(Tag::Compound(fireworks)))
}

fn star(made: Stack, dyes: [Option<u8>; CELLS], shape: &str, trail: bool, twinkle: bool) -> Stack {
    let mut explosion = Compound::new();
    explosion.insert("shape", Tag::String(shape.into()));
    explosion.insert("colors", colors(dyes));
    for (name, on) in [("has_trail", trail), ("has_twinkle", twinkle)] {
        if on {
            explosion.insert(name, Tag::Byte(1));
        }
    }
    made.with_component("firework_explosion", Some(Tag::Compound(explosion)))
}

/// The star with these colours to fade to; a star without a blast gets the small ball.
fn faded(made: Stack, dyes: [Option<u8>; CELLS]) -> Stack {
    let mut explosion = match made.component("firework_explosion") {
        Some(Tag::Compound(old)) => old.clone(),
        _ => {
            let mut plain = Compound::new();
            plain.insert("shape", Tag::String(SHAPES[0].into()));
            plain
        }
    };
    explosion.insert("fade_colors", colors(dyes));
    made.with_component("firework_explosion", Some(Tag::Compound(explosion)))
}

/// The level of an enchantment of a stack.
fn level(stack: &Stack, name: &str) -> Option<i32> {
    let Some(Tag::Compound(levels)) = stack.component("enchantments") else {
        return None;
    };
    levels.get(name).and_then(codec_int)
}

#[cfg(test)]
mod tests;
