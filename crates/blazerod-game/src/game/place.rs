//! A right click on a block (`handleUseItemOn`, `ServerPlayerGameMode.useItemOn` and
//! `BlockItem.place`): a crafting table, a barrel or a chest opens, a door, trapdoor, gate or lever changes, a block
//! is placed. A click that vanilla would answer otherwise places nothing, and the clicked blocks
//! are sent back.

use std::ops::RangeInclusive;

use blazerod_data::{Block, BlockState, Fluid, SoundEvent, properties};
use blazerod_nbt::{Compound, JavaString, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{Sound, SoundEntity, SoundHolder};
use blazerod_protocol::play::serverbound::Direction as Face;
use blazerod_protocol::{BlockPos, Identifier, VarInt};
use blazerod_text::{Arg, Color, Text};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::signs::Clicked;
use super::{Game, Playing, SHIFT, encoded, prediction, system_overlay};
use crate::block::{self, Direction, Use, has_tag};
use crate::block_data;
use crate::block_entity;
use crate::collision::{BlockView, Bounds};
use crate::container;
use crate::entities::Entity;
use crate::fluid::ALL_IMMEDIATE;
use crate::inventory::{OFFHAND, Slot, Stack};
use crate::world_change::{UPDATE_ALL, UPDATE_CLIENTS, UPDATE_KNOWN_SHAPE};

/// `SoundSource.BLOCKS`.
pub(super) const BLOCKS_SOURCE: i32 = 4;
/// A click that passed the checks of the packet, to be answered.
#[derive(Debug, Clone, Copy)]
pub(super) struct Click {
    pub pos: BlockPos,
    pub face: Face,
    pub cursor: [f32; 3],
    pub offhand: bool,
}

/// The side of the block which was clicked.
pub(super) fn towards(face: Face) -> Direction {
    match face {
        Face::Down => Direction::Down,
        Face::Up => Direction::Up,
        Face::North => Direction::North,
        Face::South => Direction::South,
        Face::West => Direction::West,
        Face::East => Direction::East,
    }
}

/// Whether the block gets to answer (`useItemOn`): the main hand, unless sneaking with something
/// in either hand.
pub(super) fn clicks_the_block(playing: &Playing, click: Click) -> bool {
    let inventory = playing.player.inventory();
    let holds = [usize::from(playing.player.selected_slot), OFFHAND]
        .iter()
        .any(|&slot| inventory.slots[slot] != Slot::Empty);
    !click.offhand && !(playing.body.data.flag(SHIFT) && holds)
}

/// Whether `useItemOn` of the block is asked for this hand: either of them, unless sneaking with
/// something in one.
pub(super) fn asks_the_block(playing: &Playing, click: Click) -> bool {
    let main = Click {
        offhand: false,
        ..click
    };
    clicks_the_block(playing, main)
}

/// Whether the block is a container with a menu.
fn opens(block: blazerod_data::Block) -> bool {
    use blazerod_data::Block;
    container::kind(block).is_some()
        && !matches!(block, Block::CHISELED_BOOKSHELF | Block::DECORATED_POT)
}

/// Whether this block takes nothing from what the hand holds, and lets the click go on: a
/// jukebox without a disc, and a lectern or a chiseled bookshelf, which keep for themselves
/// what is for them before this is asked.
fn takes_nothing(clicked: BlockState) -> bool {
    let empty = |property| clicked.get(property) == Some(false);
    match clicked.block().interaction() {
        "JukeboxBlock" => empty(properties::HAS_RECORD),
        "LecternBlock" => empty(properties::HAS_BOOK),
        "ChiseledBookShelfBlock" => true,
        _ => false,
    }
}

/// Whether a right click on this block, with a block in hand and nothing leashed, goes on to
/// place it. The other blocks that answer a click are not implemented.
fn lets_through(clicked: BlockState) -> bool {
    matches!(
        clicked.block().interaction(),
        // Opening it is answered before.
        "SignBlock" | "CeilingHangingSignBlock" | "WallHangingSignBlock" | "BlockBehaviour" | "CraftingTableBlock" | "StonecutterBlock" | "SmithingTableBlock" | "LoomBlock" | "CartographyTableBlock" | "GrindstoneBlock" | "AnvilBlock" | "EnchantingTableBlock" | "FenceBlock" | "PumpkinBlock" | "TntBlock"
        // Theirs too, or they keep shut: iron lets through, and so does the off hand.
            | "DoorBlock" | "TrapDoorBlock" | "FenceGateBlock" | "LeverBlock" | "ButtonBlock"
        // What a cauldron does not take goes on.
            | "AbstractCauldronBlock" | "AbstractBedBlock"
        // What a campfire cooks it has taken before.
            | "CampfireBlock"
        // With something in hand, a candle is not put out.
            | "CandleBlock"
        // What a composter does not compost.
            | "ComposterBlock"
        // What a note block does not keep, and a bell hit on the wrong side.
            | "NoteBlock" | "BellBlock"
        // Only its front answers, which is done before.
            | "ShelfBlock"
        // What is eaten or picked has been, if it could be. Bone meal goes on too.
            | "CakeBlock" | "CandleCakeBlock" | "SweetBerryBushBlock" | "CaveVinesBlock" | "CaveVinesPlantBlock"
    )
}

/// Whether a copper golem statue leaves the click to `item`: a waxed one to any axe, the others
/// to honeycomb, and to an axe once they have weathered (the first stage gives its golem back,
/// which is not done here).
fn statue_passes(clicked: BlockState, item: blazerod_data::Item) -> bool {
    let axe = crate::inventory::item_tagged(item, "minecraft:axes");
    match clicked.block().interaction() {
        "CopperGolemStatueBlock" => axe,
        "WeatheringCopperGolemStatueBlock" => {
            item == blazerod_data::Item::HONEYCOMB
                || (axe && clicked.block() != Block::COPPER_GOLEM_STATUE)
        }
        _ => false,
    }
}

/// How far from the clicked block an entity which reaches the cell built in may be filed: the
/// cell itself, and a body two blocks large.
const AROUND: i32 = 4;

/// The fields of the entry of `block` which the components of `stack` give. `None` if they
/// cannot all be given.
fn entry_fields(block: Block, stack: &Stack) -> Option<Compound> {
    let Some(Tag::Compound(components)) = stack.kind.raw.get("components") else {
        return None;
    };
    // Loaded on its own (`item_data`), or in the state of the block ([`with_block_state`]).
    let loaded = |name: &JavaString| {
        Identifier::parse(&name.to_string_lossy()).is_ok_and(|id| {
            let apart = ["minecraft:block_entity_data", "minecraft:block_state"];
            apart.contains(&id.as_str())
        })
    };
    if components.iter().all(|(name, _)| loaded(name)) {
        return Some(Compound::new());
    }
    match container::held_kind(block) {
        Some(_) => container::from_components(block, components),
        None => block_entity::from_components(block_entity::kind(block)?, components),
    }
}

/// `state` with what the `block_state` component of `stack` sets (`BlockItemStateProperties`):
/// a property which the block does not have, or a value which it cannot take, is passed over.
fn with_block_state(mut state: BlockState, stack: &Stack) -> BlockState {
    let Some(Tag::Compound(set)) = stack.component("block_state") else {
        return state;
    };
    for (name, value) in set.iter() {
        if let Tag::String(value) = value {
            let (name, value) = (name.to_string_lossy(), value.to_string_lossy());
            state = state.with_property(&name, &value).unwrap_or(state);
        }
    }
    state
}

/// The upper half beside a lower one which `block_state` has changed, `above` being that of the
/// lower one as it was placed (`setPlacedBy` of each).
fn upper_of(lower: BlockState, above: BlockState) -> BlockState {
    // A door's is its lower half again.
    if has_tag(lower.block(), "minecraft:doors") {
        let upper = lower.set(properties::HALF, properties::Half::Upper);
        return upper.unwrap_or(above);
    }
    // A small dripleaf hands its side up, any other plant nothing.
    match lower.get(properties::FACING) {
        Some(facing) => above.set(properties::FACING, facing).unwrap_or(above),
        None => above,
    }
}

/// A frame of an End portal with no eye yet.
fn takes_eye(state: BlockState) -> bool {
    state.block() == Block::END_PORTAL_FRAME && state.with_property("eye", "false") == Some(state)
}

/// The `block_entity_data` which `stack` brings to `block`, `None` if it brings none: that of
/// another type, or one for operators alone when `game_master` is not. An error if it would be
/// lost.
fn item_data(block: Block, stack: &Stack, game_master: bool) -> Result<Option<Compound>, ()> {
    let Some(Tag::Compound(data)) = stack.component("block_entity_data") else {
        return Ok(None);
    };
    // Without a type, it is not the component: nothing may be dropped.
    let id = data.get("id").and_then(Identifier::from_nbt).ok_or(())?;
    let kind = block_data::kind_of(block);
    let Some(kind) = kind.filter(|kind| id.as_str() == kind.name()) else {
        return Ok(None);
    };
    if block_data::operators_only(kind) && !game_master {
        return Ok(None);
    }
    match block_data::load(block, [0; 3], None, data) {
        Ok(_) => Ok(Some(data.clone())),
        Err(block_data::Unsupported) => Err(()),
    }
}

impl Game {
    /// Answers a click: the block of the hand is placed if vanilla would and the rules are known,
    /// otherwise the player may be told why not.
    pub(super) fn place(&mut self, id: i32, click: Click) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let BlockPos { x, y, z } = click.pos;
        let Some(chunk) = self.chunks.get(super::prediction::chunk_of(click.pos)) else {
            return;
        };
        let min = chunk.chunk.min_y();
        let max = min + chunk.chunk.sections().len() as i32 * 16 - 1;
        if y > max {
            return self.build_limit(id, "build.tooHigh", max);
        }
        if y < min {
            return self.build_limit(id, "build.tooLow", min);
        }
        if self.protected(playing, click.pos) {
            let at = format!("{x}, {y}, {z}");
            return self.overlay(id, "build.spawn_protection", at.into());
        }
        // `mayInteract`, whose refusal vanilla words as the height limit.
        if playing.awaiting_teleport() || !self.border.holds_block(x, z) {
            return self.build_limit(id, "build.tooHigh", max);
        }

        let spectator = playing.player.game_mode == GameType::Spectator;
        if self.click_sign(id, click) == Clicked::Taken {
            return;
        }
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        if let Some(state) = self.answering(playing, click) {
            let menu = [
                blazerod_data::Block::CRAFTING_TABLE,
                blazerod_data::Block::STONECUTTER,
                blazerod_data::Block::SMITHING_TABLE,
                blazerod_data::Block::LOOM,
                blazerod_data::Block::GRINDSTONE,
                blazerod_data::Block::ENCHANTING_TABLE,
            ]
            .contains(&state.block())
                || super::window::anvil::is_anvil(state.block())
                || state.block() == blazerod_data::Block::ENDER_CHEST
                || state.block() == blazerod_data::Block::BEACON
                || opens(state.block());
            // A spectator only looks (`CONSUME`).
            if menu && !spectator {
                self.swing_arm(id, click.offhand);
            }
            if state.block() == blazerod_data::Block::CRAFTING_TABLE {
                return self.open_table(id, click.pos);
            }
            if state.block() == blazerod_data::Block::STONECUTTER {
                return self.open_stonecutter(id, click.pos);
            }
            if state.block() == blazerod_data::Block::SMITHING_TABLE {
                return self.open_smithing(id, click.pos);
            }
            if state.block() == blazerod_data::Block::LOOM {
                return self.open_loom(id, click.pos);
            }
            if state.block() == blazerod_data::Block::CARTOGRAPHY_TABLE {
                return self.open_cartography(id, click.pos);
            }
            if state.block() == blazerod_data::Block::GRINDSTONE {
                return self.open_grindstone(id, click.pos);
            }
            if state.block() == blazerod_data::Block::ENCHANTING_TABLE {
                return self.open_enchanting(id, click.pos);
            }
            if super::window::anvil::is_anvil(state.block()) {
                return self.open_anvil(id, click.pos);
            }
            if state.block().class() == "ShelfBlock" && self.use_shelf(id, click, state) {
                return;
            }
            if state.block() == blazerod_data::Block::ENDER_CHEST {
                return self.open_ender_chest(id, click.pos);
            }
            if state.block() == blazerod_data::Block::BEACON {
                return self.open_beacon(id, click.pos);
            }
            if opens(state.block()) {
                return self.open_container(id, click.pos, state);
            }
        }
        if self.use_bed(id, click)
            || self.use_cauldron(id, click)
            || self.use_flower_pot(id, click)
            || self.use_composter(id, click)
            || self.use_snack(id, click)
            || self.use_anchor(id, click)
            || self.use_hive(id, click)
            || self.use_campfire(id, click)
            || self.use_vault(id, click)
            || self.use_lectern(id, click)
            || self.use_jukebox(id, click)
            || self.use_bookshelf(id, click)
            || self.use_pot(id, click)
            || self.use_sound_block(id, click)
            || self.use_block(id, click)
        {
            return;
        }
        let Some(playing) = self.players.get(&id) else {
            return;
        };

        let selected = usize::from(playing.player.selected_slot);
        let slot = if click.offhand { OFFHAND } else { selected };
        let block_item = match &playing.player.inventory().slots[slot] {
            Slot::Stack(stack) => stack.kind.item.block_item().is_some(),
            _ => false,
        };
        // Theirs is the use which aims at water: the click passes them by (`useOn`).
        let floats = playing.floating_slot(click.offhand).is_some();
        if floats || self.try_place(id, click, slot, min..=max) || !block_item {
            return;
        }
        // A block that was not placed, against the limit of the world.
        match click.face {
            Face::Up if y >= max => {
                // Twice, as `handleUseItemOn`.
                self.build_limit(id, "build.tooHigh", max);
                self.build_limit(id, "build.tooHigh", max);
            }
            Face::Down if y <= min => self.build_limit(id, "build.tooLow", min),
            _ => {}
        }
    }

    /// The boxes which may stop a block being placed at or beside `clicked` (`isUnobstructed`,
    /// `blocksBuilding`): the players but the spectators, the creatures, falling blocks and
    /// lit TNT.
    fn in_the_way(&self, clicked: [i32; 3]) -> Vec<Bounds> {
        let mut boxes: Vec<Bounds> = self
            .players
            .values()
            // A removed body is in nobody's way.
            .filter(|other| other.player.game_mode != GameType::Spectator && !other.death.buried)
            .map(|other| other.size().bounds(other.player.position))
            .collect();
        // Only the sections around are looked into, however many entities the world holds.
        let section = |by: i32| clicked.map(|c| c.saturating_add(by) >> 4);
        let stops = |_, entity: &Entity| {
            let building = matches!(
                entity,
                Entity::Mob(_)
                    | Entity::Falling(_)
                    | Entity::Tnt(_)
                    | Entity::Boat(_)
                    | Entity::Minecart(_)
                    | Entity::EndCrystal(_)
            ) || matches!(entity, Entity::ArmorStand(stand) if !stand.marker);
            building && !entity.removed()
        };
        let mut found = Vec::new();
        let store = &self.entities.store;
        store.find(section(-AROUND), section(AROUND), None, stops, &mut found);
        boxes.extend(
            found
                .iter()
                .map(|&at| store.entry(at).entity.body().bounds()),
        );
        boxes
    }

    /// `BlockItem.place` of the shulker box `stack` into the cell `target` by a dispenser, as
    /// if its face `face` had been clicked. False if it may not go there.
    pub(super) fn place_dispensed(
        &mut self,
        target @ [x, y, z]: [i32; 3],
        face: Direction,
        stack: &Stack,
    ) -> bool {
        let Some((min, max)) = prediction::heights(&self.chunks, BlockPos { x, y, z }) else {
            return false;
        };
        let entities = self.in_the_way(target);
        let used = Use {
            item: stack.kind.item,
            clicked: target,
            face,
            cursor: [0.5; 3],
            sneaking: false,
            yaw: 0.0,
            pitch: 0.0,
            heights: min..=max,
            entities: &entities,
        };
        let Ok(placed) = block::place(&self.chunks, &used) else {
            return false;
        };
        // A cell which cannot be replaced is not placed beside.
        if placed.pos != target {
            return false;
        }
        let fields = stack
            .has_patch()
            .then(|| entry_fields(placed.state.block(), stack));
        // Nobody places it: nothing for operators alone.
        let Ok(data) = item_data(placed.state.block(), stack, false) else {
            return false;
        };
        if fields == Some(None) || !self.chunks.change_block(target, placed.state, UPDATE_ALL) {
            return false;
        }
        let changed = with_block_state(placed.state, stack);
        if changed != placed.state {
            self.chunks.change_block(target, changed, UPDATE_CLIENTS);
        }
        if let Some(data) = data {
            self.chunks.load_item_data(target, &data);
        }
        if let Some(Some(fields)) = fields {
            self.chunks.fill_container(target, fields);
        }
        self.place_sound(None, target, placed.state);
        true
    }

    /// The clicked block, if it gets to answer (`useItemOn`): any click of a spectator, else the
    /// main hand's unless sneaking with something in either hand.
    fn answering(&self, playing: &Playing, click: Click) -> Option<BlockState> {
        let BlockPos { x, y, z } = click.pos;
        let spectator = playing.player.game_mode == GameType::Spectator;
        let answers = spectator || clicks_the_block(playing, click);
        self.chunks.block_state(x, y, z).filter(|_| answers)
    }

    /// `useItemOn` of `AbstractCandleBlock`: an empty hand puts a lit candle out, one on a cake
    /// when the upper half is clicked. False if it does not.
    fn put_out_candle(&mut self, id: i32, click: Click, state: BlockState) -> bool {
        let candle = match state.block().interaction() {
            "CandleBlock" => true,
            "CandleCakeBlock" => click.cursor[1] > 0.5,
            _ => false,
        };
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let selected = usize::from(playing.player.selected_slot);
        let slot = if click.offhand { OFFHAND } else { selected };
        let empty = playing.player.inventory().slots[slot] == Slot::Empty;
        if !candle || !empty || state.get(properties::LIT) != Some(true) {
            return false;
        }
        let Some(out) = state.set(properties::LIT, false) else {
            return false;
        };
        let pos = [click.pos.x, click.pos.y, click.pos.z];
        self.chunks.change_block(pos, out, ALL_IMMEDIATE);
        let at = pos.map(|c| f64::from(c) + 0.5);
        let sound = i32::from(SoundEvent::BLOCK_CANDLE_EXTINGUISH.id());
        self.play_sound(None, at, sound, BLOCKS_SOURCE, 1.0, 1.0);
        true
    }

    /// `useWithoutItem` of a block that only changes its own state. False if it does not answer.
    fn use_block(&mut self, id: i32, click: Click) -> bool {
        let BlockPos { x, y, z } = click.pos;
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let spectator = playing.player.game_mode == GameType::Spectator;
        let Some(clicked) = self.chunks.block_state(x, y, z) else {
            return false;
        };
        // `MovingPistonBlock.useWithoutItem`: one which carries nothing goes.
        if clicked.block() == blazerod_data::Block::MOVING_PISTON
            && !spectator
            && clicks_the_block(playing, click)
            && self.chunks.moving([x, y, z]).is_none()
        {
            let air = blazerod_data::Block::AIR.default_state();
            self.chunks.change_block([x, y, z], air, UPDATE_ALL);
            return true;
        }
        let hands_on =
            !spectator && playing.player.abilities.may_build && asks_the_block(playing, click);
        if hands_on && self.put_out_candle(id, click, clicked) {
            return true;
        }
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let abilities = &playing.player.abilities;
        if !spectator
            && abilities.may_build
            && clicks_the_block(playing, click)
            && self.chunks.use_redstone([x, y, z])
        {
            self.comparator_click(id, [x, y, z]);
            self.swing_arm(id, false);
            return true;
        }
        if clicked.block() == Block::DAYLIGHT_DETECTOR {
            let Some(playing) = self.players.get(&id) else {
                return false;
            };
            let may = !spectator && playing.player.abilities.may_build;
            if may && clicks_the_block(playing, click) {
                self.invert_detector([x, y, z], clicked);
                self.swing_arm(id, false);
                return true;
            }
        }
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let used = block::used(clicked, playing.player.yaw);
        let answers = used.is_some() || block::held_down(clicked);
        if !answers || spectator || !clicks_the_block(playing, click) {
            return false;
        }
        let Some(used) = used else {
            return true;
        };
        self.chunks.write_used([x, y, z], &used);
        self.wet_trapdoor([x, y, z], used.state);
        let pitch = used
            .pitch
            .unwrap_or_else(|| self.entities.random.next_float() * 0.1 + 0.9);
        let except = (!used.echoed).then_some(id);
        let at = [x, y, z].map(|c| f64::from(c) + 0.5);
        self.play_sound(except, at, used.sound, BLOCKS_SOURCE, used.volume, pitch);
        self.swing_arm(id, false);
        true
    }

    /// A trapdoor which turns in water makes it flow (`TrapDoorBlock.toggle`).
    pub(super) fn wet_trapdoor(&mut self, pos: [i32; 3], state: BlockState) {
        if state.block().shape_update() == "TrapDoorBlock"
            && state.get(properties::WATERLOGGED) == Some(true)
        {
            let delay = self.chunks.fluid_rules.tick_delay(Fluid::WATER);
            self.chunks.schedule_fluid_tick(pos, Fluid::WATER, delay);
        }
    }

    /// The click of a comparator turned by `id`, whose client has played it already.
    fn comparator_click(&mut self, id: i32, pos @ [x, y, z]: [i32; 3]) {
        let state = self.chunks.block_state(x, y, z);
        let Some(mode) = state
            .filter(|state| state.block() == Block::COMPARATOR)
            .and_then(|state| state.get(properties::MODE))
        else {
            return;
        };
        let pitch = if mode == properties::Mode::Subtract {
            0.55
        } else {
            0.5
        };
        let sound = i32::from(SoundEvent::BLOCK_COMPARATOR_CLICK.id());
        let at = pos.map(|c| f64::from(c) + 0.5);
        self.play_sound(Some(id), at, sound, BLOCKS_SOURCE, 0.3, pitch);
    }

    /// `ServerPlayerGameMode.useItemOn`, as far as placing goes. False if nothing came of it;
    /// true also when the clicked block would have answered in vanilla, which is not implemented.
    pub(super) fn try_place(
        &mut self,
        id: i32,
        click: Click,
        slot: usize,
        heights: RangeInclusive<i32>,
    ) -> bool {
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        // Adventure mode places through `can_place_on`, which is not read.
        if playing.player.game_mode == GameType::Spectator || !playing.player.abilities.may_build {
            return false;
        }
        let BlockPos { x, y, z } = click.pos;
        let mut inventory = playing.player.inventory();
        // Sneaking skips what the clicked block does: the hand that places holds something.
        let sneaking = playing.body.data.flag(SHIFT);
        let Some(clicked) = self.chunks.block_state(x, y, z) else {
            return false;
        };
        let lighter = matches!(&inventory.slots[slot], Slot::Stack(stack)
            if super::ignite::lights(stack.kind.item));
        let statue = matches!(&inventory.slots[slot], Slot::Stack(stack)
            if statue_passes(clicked, stack.kind.item));
        if !sneaking
            && !lets_through(clicked)
            && !takes_nothing(clicked)
            && !(lighter && super::ignite::passes(clicked))
            && !statue
        {
            return true;
        }
        let Slot::Stack(stack) = &inventory.slots[slot] else {
            return false;
        };
        let item = stack.kind.item;
        if item == blazerod_data::Item::ENDER_EYE && takes_eye(clicked) {
            return self.put_eye(id, click, slot);
        }
        if item == blazerod_data::Item::BRUSH {
            return self.raise_brush(id, click.offhand);
        }
        if item == blazerod_data::Item::ARMOR_STAND {
            return self.place_armor_stand(id, click, slot, &heights);
        }
        if matches!(
            item,
            blazerod_data::Item::ITEM_FRAME
                | blazerod_data::Item::GLOW_ITEM_FRAME
                | blazerod_data::Item::PAINTING
        ) {
            return self.hang_frame(id, click, slot, &heights);
        }
        if item == blazerod_data::Item::MINECART {
            return self.cart_on_rail(id, click, slot);
        }
        if super::spawn_eggs::is_egg(item) {
            // The client swings by itself.
            return self.egg_on_block(id, click, slot);
        }
        if matches!(
            item,
            blazerod_data::Item::POTION
                | blazerod_data::Item::SPLASH_POTION
                | blazerod_data::Item::LINGERING_POTION
        ) {
            return self.pour_mud(id, click, slot);
        }
        if item == blazerod_data::Item::FIREWORK_ROCKET {
            return self.rocket_on_block(id, click, slot);
        }
        if item == blazerod_data::Item::HONEYCOMB {
            return self.wax(id, click, slot);
        }
        if item == blazerod_data::Item::END_CRYSTAL {
            let placed = self.place_end_crystal(id, click, slot);
            if placed {
                self.swing_arm(id, click.offhand);
            }
            return placed;
        }
        if item == blazerod_data::Item::COMPASS
            && self
                .chunks
                .block_state(x, y, z)
                .is_some_and(|s| s.block() == Block::LODESTONE)
        {
            let bound = self.magnetize(id, click, slot);
            if bound {
                self.swing_arm(id, click.offhand);
            }
            return bound;
        }
        // `Item.useOn`, which the items that place a block replace with their own.
        let places = Block::from_name(item.name()).is_some();
        if !places && super::transform::transformer(stack).is_some() {
            return self.transform(id, click, slot);
        }
        if lighter {
            let lit = self.ignite(id, click, slot, item);
            if lit {
                self.swing_arm(id, click.offhand);
            }
            return lit;
        }
        if item == blazerod_data::Item::BONE_MEAL {
            let grew = self.bone_meal(id, click, slot);
            // `SUCCESS_SERVER`: the client leaves the swing to the server.
            if grew {
                self.swing_arm_of_all(id, click.offhand);
            }
            return grew;
        }
        let held = stack.clone();
        let patched = stack.has_patch();
        let consumes = !playing.player.abilities.instabuild;
        // `canUseGameMasterBlocks`.
        let game_master = !consumes && self.commands.level(playing.uuid) >= 2;
        if consumes && !inventory.take_one(slot) {
            return false;
        }
        // `SolidBucketItem.useOn`: the hand keeps the bucket.
        if consumes && item == blazerod_data::Item::POWDER_SNOW_BUCKET {
            let empty = Stack::plain(blazerod_data::Item::BUCKET, 1);
            inventory.slots[slot] = Slot::Stack(empty);
        }

        let entities = self.in_the_way([x, y, z]);
        let face = towards(click.face);
        let used = Use {
            item,
            clicked: [x, y, z],
            face,
            cursor: click.cursor,
            sneaking,
            yaw: playing.player.yaw,
            pitch: playing.player.pitch,
            heights: heights.clone(),
            entities: &entities,
        };
        // Refused or unknown, the client already receives the blocks it clicked.
        let Ok(mut placed) = block::place(&self.chunks, &used) else {
            return false;
        };
        // `getStateForPlacement(RandomSource)`: a head of kelp or of vines laid by hand.
        placed.state = block::placed_age(placed.state, &mut self.loot.level);
        // Applied once the block stands, as vanilla: what is written beside it then follows it.
        let changed = with_block_state(placed.state, &held);
        // A block entity keeps the components of its stack (`applyComponentsFromItemStack`): only
        // the containers and the banners take them, placing any other would lose them.
        let mut fields = None;
        let mut data = None;
        if patched && placed.state.block_entity() {
            let Ok(brought) = item_data(placed.state.block(), &held, game_master) else {
                return false;
            };
            data = brought;
            let Some(taken) = entry_fields(placed.state.block(), &held) else {
                return false;
            };
            fields = Some(taken);
        }

        // The head of a bed goes beside its foot (`AbstractBedBlock.setPlacedBy`).
        let head = (changed.block().placement() == "AbstractBedBlock")
            .then(|| {
                let facing = Direction::of(changed.get(properties::FACING)?);
                let state = changed.set(properties::PART, properties::Part::Head)?;
                Some((facing.from(placed.pos), state))
            })
            .flatten();
        // `isWithinBounds` of the world border.
        if head.is_some_and(|([x, _, z], _)| !self.border.holds_block(x, z)) {
            return false;
        }

        let [px, py, pz] = placed.pos;
        let top = [px, py + 1, pz];
        if placed.above.is_some() {
            // `DoubleHighBlockItem.placeBlock`: what was above goes without its own updates. The
            // water it would leave is overwritten by the upper half.
            let air = blazerod_data::Block::AIR.default_state();
            let flags = UPDATE_ALL | UPDATE_KNOWN_SHAPE;
            self.chunks.change_block(top, air, flags);
        }
        if !self
            .chunks
            .change_block(placed.pos, placed.state, UPDATE_ALL)
        {
            return false;
        }
        if changed != placed.state {
            self.chunks
                .change_block(placed.pos, changed, UPDATE_CLIENTS);
            placed.above = placed.above.map(|above| upper_of(changed, above));
            placed.state = changed;
        }
        if let Some(above) = placed.above {
            self.chunks.change_block(top, above, UPDATE_ALL);
        }
        // `TripWireHookBlock.setPlacedBy`.
        if placed.state.block() == blazerod_data::Block::TRIPWIRE_HOOK {
            let state = placed.state;
            self.chunks
                .check_hooks(placed.pos, state, false, false, None);
        }
        // `CoralBlock.getStateForPlacement`: the full blocks ask for their tick as they are placed.
        if placed.state.block().class() == "CoralBlock" {
            self.chunks.coral_asks_tick(placed.pos, placed.state);
        }
        if placed.state.block() == blazerod_data::Block::DECORATED_POT {
            // The item's own `pot_decorations`: four bricks, which vanilla writes too.
            let mut sherds = Compound::new();
            for side in ["back", "left", "right", "front"] {
                let mut brick = Compound::new();
                brick.insert("id", Tag::String("minecraft:brick".into()));
                sherds.insert(side, Tag::Compound(brick));
            }
            let mut pot = Compound::new();
            pot.insert("sherds", Tag::Compound(sherds));
            self.chunks.fill_container(placed.pos, pot);
        }
        // `setPlacedBy` of a crafter placed where it has a signal.
        if placed.state.block() == Block::CRAFTER
            && placed.state.get(properties::TRIGGERED) == Some(true)
        {
            self.chunks.crafter_signalled(placed.pos);
            self.chunks.schedule_tick(
                placed.pos,
                Block::CRAFTER,
                4,
                blazerod_world::ticks::NORMAL_PRIORITY,
            );
        }
        // `WitherSkullBlock.setPlacedBy`, of both kinds of the skull.
        self.build_wither(placed.pos);
        // `setPlacedBy` of a repeater or a comparator.
        self.chunks.diode_placed(placed.pos);
        if placed.state.block() == Block::PALE_MOSS_CARPET {
            let random = &mut self.loot.level;
            if let Some(grown) = block::topper(&self.chunks, heights, placed.pos, &mut || {
                random.next_bool()
            }) {
                self.chunks.change_block(top, grown, UPDATE_ALL);
            }
        }
        if let Some((at, state)) = head {
            self.chunks.change_block(at, state, UPDATE_ALL);
        }
        let copied = fields.is_some();
        if let Some(data) = data {
            self.chunks.load_item_data(placed.pos, &data);
        }
        if let Some(fields) = fields {
            self.chunks.fill_container(placed.pos, fields);
        }
        if consumes && let Some(playing) = self.players.get_mut(&id) {
            *playing.player.inventory_mut() = inventory;
            playing.body.equipment.touch();
        }
        // Copying a large container costs like building it: the next one waits (`must_wait`).
        if copied && let Some(playing) = self.players.get_mut(&id) {
            playing.player.inventory_mut().built += held.kind.weight;
        }
        self.place_sound(Some(id), placed.pos, placed.state);
        // `DriedGhastBlock.setPlacedBy`: a cry of its own, which the placer hears from here.
        if placed.state.block() == Block::DRIED_GHAST {
            let sound = if placed.state.get(properties::WATERLOGGED) == Some(true) {
                SoundEvent::BLOCK_DRIED_GHAST_PLACE_IN_WATER
            } else {
                SoundEvent::BLOCK_DRIED_GHAST_PLACE
            };
            let at = placed.pos.map(|c| f64::from(c) + 0.5);
            self.play_sound(None, at, i32::from(sound.id()), BLOCKS_SOURCE, 1.0, 1.0);
        }
        self.swing_arm(id, click.offhand);
        self.sign_placed(id, placed.pos);
        true
    }

    pub(super) fn build_limit(&mut self, id: i32, key: &'static str, limit: i32) {
        self.overlay(id, key, limit.into());
    }

    /// `isUnderSpawnProtection`: nothing is protected while there is no operator.
    pub(super) fn protected(&self, playing: &Playing, pos: BlockPos) -> bool {
        let rules = &self.rules;
        let radius = rules.spawn_protection;
        let operators = &self.commands.operators;
        if operators.is_empty() || operators.contains_key(&playing.uuid) || radius <= 0 {
            return false;
        }
        let [x, _, z] = rules.spawn.pos;
        let away = pos.x.abs_diff(x).max(pos.z.abs_diff(z));
        playing.player.dimension.as_str() == rules.spawn.dimension && away <= radius.unsigned_abs()
    }

    /// A red message above the action bar.
    pub(super) fn overlay(&mut self, id: i32, key: &'static str, arg: Arg) {
        let message = Text::translatable(key).arg(arg).color(Color::RED);
        if let Some(playing) = self.players.get_mut(&id)
            && let Ok(out) = system_overlay(&message)
        {
            playing.out.push(out);
        }
    }

    /// The sound of a placed block.
    fn place_sound(&mut self, placer: Option<i32>, [x, y, z]: [i32; 3], state: BlockState) {
        let Some(sound) = state.block().place_sound() else {
            return;
        };
        let at = [x, y, z].map(|c| f64::from(c) + 0.5);
        // `SolidBucketItem.getPlaceSound`: powder snow only comes from its bucket.
        let event = if state.block() == Block::POWDER_SNOW {
            i32::from(SoundEvent::ITEM_BUCKET_EMPTY_POWDER_SNOW.id())
        } else {
            sound.event
        };
        let volume = (sound.volume + 1.0) / 2.0;
        let pitch = sound.pitch * 0.8;
        self.play_sound(placer, at, event, BLOCKS_SOURCE, volume, pitch);
    }

    /// `level.playSound`: the players in range but `except`, whose client plays it.
    pub(super) fn play_sound(
        &mut self,
        except: Option<i32>,
        at: [f64; 3],
        event: i32,
        source: i32,
        volume: f32,
        pitch: f32,
    ) {
        let seed = self.sound_seed(at);
        let sound = SoundHolder::Registered(event);
        self.play_held_sound(except, at, sound, source, volume, pitch, seed);
    }

    /// Picks the variant each client plays of a sound made at `at`.
    pub(super) fn sound_seed(&self, at: [f64; 3]) -> i64 {
        let [x, y, z] = at.map(|c| i64::from((c * 8.0) as i32));
        let seed = (self.time as u64)
            .wrapping_mul(0x9E37_79B9_7F4A_7C15)
            .wrapping_add((x * 3 + y * 5 + z * 7) as u64);
        seed as i64
    }

    /// `level.playSound` of an entity: it goes where the entity `entity`, now at `at`, goes.
    /// Wherever vanilla names an entity and not a point, this and not [`Self::play_sound`].
    #[expect(clippy::too_many_arguments, reason = "the fields of the packet")]
    pub(super) fn play_entity_sound(
        &mut self,
        except: Option<i32>,
        entity: i32,
        at: [f64; 3],
        event: i32,
        source: i32,
        volume: f32,
        pitch: f32,
    ) {
        let packet = Clientbound::SoundEntity(SoundEntity {
            sound: SoundHolder::Registered(event),
            source: VarInt(source),
            entity_id: VarInt(entity),
            volume,
            pitch,
            seed: self.sound_seed(at),
        });
        self.send_in_earshot(except, at, volume, &packet);
    }

    /// [`Self::play_sound`], of a sound which may be given by its name, with its seed.
    #[expect(clippy::too_many_arguments, reason = "the fields of the packet")]
    pub(super) fn play_held_sound(
        &mut self,
        except: Option<i32>,
        at: [f64; 3],
        sound: SoundHolder,
        source: i32,
        volume: f32,
        pitch: f32,
        seed: i64,
    ) {
        let eighths = at.map(|c| (c * 8.0) as i32);
        let packet = Clientbound::Sound(Sound {
            sound,
            source: VarInt(source),
            x: eighths[0],
            y: eighths[1],
            z: eighths[2],
            volume,
            pitch,
            seed,
        });
        self.send_in_earshot(except, at, volume, &packet);
    }

    /// Sends `packet` to the players who hear a sound of `volume` made at `at`, but `except`.
    fn send_in_earshot(
        &mut self,
        except: Option<i32>,
        at: [f64; 3],
        volume: f32,
        packet: &Clientbound,
    ) {
        let range = f64::from(volume.max(1.0)) * 16.0;
        let Ok(out) = encoded(packet) else {
            return;
        };
        for (&id, playing) in &mut self.players {
            let away = playing.player.position.iter().zip(at);
            let squared: f64 = away.map(|(&from, to)| (to - from).powi(2)).sum();
            if Some(id) != except && squared < range * range {
                playing.out.push(out.clone());
            }
        }
    }
}

#[cfg(test)]
mod banner_tests;
#[cfg(test)]
mod block_entity_tests;
#[cfg(test)]
mod every_block;
#[cfg(test)]
mod plant_tests;
#[cfg(test)]
mod scaffolding_tests;
#[cfg(test)]
mod small_tests;
#[cfg(test)]
pub(super) mod tests;
#[cfg(test)]
mod water_plant_tests;

#[cfg(test)]
mod data_tests;
