//! What a dispenser uses on the block in front: buckets, bottles, bone meal, flint and steel,
//! shears, glowstone and shulker boxes.

use blazerod_data::{Block, BlockState, Fluid, Item, ParticleType, SoundEvent, properties};
use blazerod_protocol::BlockPos;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use super::super::buckets::content;
use super::super::cauldrons::{is_water, water_bottle};
use super::super::place::BLOCKS_SOURCE;
use crate::block::{Direction, has_tag};
use crate::collision::BlockView;
use crate::fluid::bucket::{Emptied, User};
use crate::inventory::{Slot, Stack};
use crate::loot::{Context, Tool};
use crate::world_change::UPDATE_ALL;

/// `LevelEvent.PARTICLES_DESTROY_BLOCK`, and the click of a drop.
const BREAK: i32 = 2001;
const CLICK: i32 = 1000;
/// A dispenser is nobody: no sneaking, and nothing which only creative may do.
const NOBODY: User = User {
    sneaking: false,
    creative: false,
};

/// The slot of the dispenser which was drawn.
type Drawn = ([i32; 3], usize);

fn centre(pos: [i32; 3]) -> [f64; 3] {
    pos.map(|c| f64::from(c) + 0.5)
}

impl Game {
    /// Whether `stack` is a tool: used or refused here. False leaves it to be thrown, worn or
    /// dropped.
    pub(super) fn use_tool(&mut self, drawn: Drawn, facing: Direction, stack: &Stack) -> bool {
        let (pos, _) = drawn;
        let target = facing.from(pos);
        match stack.kind.item.defaults().dispense {
            Some("minecraft:empty_bucket") => self.fill_bucket(drawn, facing, target, stack),
            Some("minecraft:filled_bucket") => self.pour_bucket(drawn, facing, target, stack),
            Some("minecraft:glass_bottle") => self.fill_bottle(drawn, facing, target, stack),
            Some("minecraft:potion") => self.make_mud(drawn, facing, target, stack),
            Some("minecraft:bone_meal") => {
                self.dispense_bone_meal(drawn, facing, target, stack);
                true
            }
            Some("minecraft:flint_and_steel") => {
                self.dispense_flint(drawn, facing, target, stack);
                true
            }
            Some("minecraft:tnt") => {
                self.dispense_tnt(drawn, facing, target, stack);
                true
            }
            Some("minecraft:shears") => {
                self.dispense_shears(drawn, facing, target, stack);
                true
            }
            Some("minecraft:glowstone") => self.charge_anchor(drawn, facing, target, stack),
            Some("minecraft:shulker_box") => {
                self.dispense_box(drawn, facing, target, stack);
                true
            }
            _ => false,
        }
    }

    /// `FillBucketDispenseBehavior`. False if there is nothing to take: the bucket is dropped.
    fn fill_bucket(
        &mut self,
        drawn: Drawn,
        facing: Direction,
        target @ [x, y, z]: [i32; 3],
        stack: &Stack,
    ) -> bool {
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return false;
        };
        let Some(taken) = self.chunks.pick_up(target, NOBODY) else {
            return false;
        };
        let Some(full) = Item::from_name(taken.item) else {
            return false;
        };
        if state.block() == Block::POWDER_SNOW {
            self.level_event(BREAK, target, state.id().into());
        }
        let sound = i32::from(taken.sound.id());
        self.play_sound(None, centre(target), sound, BLOCKS_SOURCE, 1.0, 1.0);
        self.leave_behind(drawn, facing, stack, Stack::plain(full, 1));
        self.clicked(drawn.0, facing);
        true
    }

    /// `EmptyBucketDispenseBehavior`, for water and lava. False if it may not be poured: the
    /// bucket is dropped.
    fn pour_bucket(
        &mut self,
        drawn: Drawn,
        facing: Direction,
        target: [i32; 3],
        stack: &Stack,
    ) -> bool {
        if stack.kind.item == Item::POWDER_SNOW_BUCKET {
            return self.pour_powder_snow(drawn, facing, target, stack);
        }
        let Some(fluid) = content(stack.kind.item) else {
            // Fish are not poured yet.
            self.failed(drawn.0, facing);
            return true;
        };
        let Some(emptied) = self.chunks.empty_bucket(target, None, fluid, NOBODY) else {
            return false;
        };
        match emptied {
            Emptied::Poured(at) => {
                let sound = match fluid {
                    Fluid::LAVA => SoundEvent::ITEM_BUCKET_EMPTY_LAVA,
                    _ => SoundEvent::ITEM_BUCKET_EMPTY,
                };
                let sound = i32::from(sound.id());
                self.play_sound(None, centre(at), sound, BLOCKS_SOURCE, 1.0, 1.0);
            }
            Emptied::Evaporated(at) => {
                let pitch = self.triangle(2.6, 0.8);
                let sound = i32::from(SoundEvent::BLOCK_FIRE_EXTINGUISH.id());
                self.play_sound(None, centre(at), sound, BLOCKS_SOURCE, 0.5, pitch);
                self.evaporation_smoke(centre(at));
            }
        }
        self.leave_behind(drawn, facing, stack, Stack::plain(Item::BUCKET, 1));
        self.clicked(drawn.0, facing);
        true
    }

    /// `SolidBucketItem.emptyContents`: into air alone. False if it is not: the bucket is
    /// dropped.
    fn pour_powder_snow(
        &mut self,
        drawn: Drawn,
        facing: Direction,
        target @ [x, y, z]: [i32; 3],
        stack: &Stack,
    ) -> bool {
        let there = self.chunks.block_state(x, y, z);
        if !there.is_some_and(BlockState::air) {
            return false;
        }
        let snow = Block::POWDER_SNOW.default_state();
        self.chunks.change_block(target, snow, UPDATE_ALL);
        let sound = i32::from(SoundEvent::ITEM_BUCKET_EMPTY_POWDER_SNOW.id());
        self.play_sound(None, centre(target), sound, BLOCKS_SOURCE, 1.0, 1.0);
        self.leave_behind(drawn, facing, stack, Stack::plain(Item::BUCKET, 1));
        self.clicked(drawn.0, facing);
        true
    }

    /// `FillBottleDispenseBehavior`: honey from a full hive, or water. False if there is
    /// nothing to fill it with.
    fn fill_bottle(
        &mut self,
        drawn: Drawn,
        facing: Direction,
        [x, y, z]: [i32; 3],
        stack: &Stack,
    ) -> bool {
        let Some(state) = self.chunks.block_state(x, y, z) else {
            return false;
        };
        let bottle = if self.empty_hive([x, y, z], state) {
            Stack::plain(Item::HONEY_BOTTLE, 1)
        } else {
            let water = state.fluid() == Fluid::WATER;
            let Some(bottle) = water.then(water_bottle).flatten() else {
                return false;
            };
            bottle
        };
        self.leave_behind(drawn, facing, stack, bottle);
        let pos = drawn.0;
        self.smoke(pos, facing);
        let out = facing.from([0; 3]).map(f64::from);
        let middle = centre(pos);
        let heard = [0, 1, 2].map(|a| middle[a] + 0.5 * out[a]);
        let sound = i32::from(SoundEvent::ITEM_BOTTLE_FILL.id());
        self.play_sound(None, heard, sound, BLOCKS_SOURCE, 1.0, 1.0);
        true
    }

    /// `ConvertToMudDispenseBehavior`: a bottle of water wets dirt. False for another potion
    /// or block: it is dropped.
    fn make_mud(
        &mut self,
        drawn: Drawn,
        facing: Direction,
        target @ [x, y, z]: [i32; 3],
        stack: &Stack,
    ) -> bool {
        let dirt = self
            .chunks
            .block_state(x, y, z)
            .is_some_and(|state| has_tag(state.block(), "minecraft:convertible_to_mud"));
        if !dirt || !is_water(stack) {
            return false;
        }
        let pos @ [from_x, from_y, from_z] = drawn.0;
        for _ in 0..5 {
            let random = &mut self.loot.level;
            let at = [
                f64::from(from_x) + random.next_double(),
                f64::from(from_y + 1),
                f64::from(from_z) + random.next_double(),
            ];
            self.send_particles(ParticleType::SPLASH, at, [0.0; 3], 1.0, 1);
        }
        let sound = i32::from(SoundEvent::ITEM_BOTTLE_EMPTY.id());
        self.play_sound(None, centre(pos), sound, BLOCKS_SOURCE, 1.0, 1.0);
        self.chunks
            .change_block(target, Block::MUD.default_state(), UPDATE_ALL);
        self.leave_behind(drawn, facing, stack, Stack::plain(Item::GLASS_BOTTLE, 1));
        self.clicked(pos, facing);
        true
    }

    /// `GrowPlantDispenseBehavior`, on land only.
    fn dispense_bone_meal(
        &mut self,
        (pos, slot): Drawn,
        facing: Direction,
        [x, y, z]: [i32; 3],
        stack: &Stack,
    ) {
        let grown = self.grow(BlockPos { x, y, z }, |game| {
            game.take_drawn(pos, slot, stack);
            true
        });
        if grown {
            self.clicked(pos, facing);
        } else {
            self.failed(pos, facing);
        }
    }

    /// `SpawnTNTDispenseBehavior`: a lit one comes out in front, unless the rules forbid it.
    fn dispense_tnt(
        &mut self,
        (pos, slot): Drawn,
        facing: Direction,
        target: [i32; 3],
        stack: &Stack,
    ) {
        if self.chunks.tnt_inert {
            self.failed(pos, facing);
            return;
        }
        self.prime_tnt(target);
        self.take_drawn(pos, slot, stack);
        self.clicked(pos, facing);
    }

    /// `IgniteDispenseBehavior`: a fire, a campfire or candle lit, or TNT lit.
    fn dispense_flint(
        &mut self,
        (pos, slot): Drawn,
        facing: Direction,
        target @ [x, y, z]: [i32; 3],
        stack: &Stack,
    ) {
        let lit = self.set_fire(target)
            || self
                .chunks
                .block_state(x, y, z)
                .is_some_and(|state| self.light_up(target, state))
            || self.light_tnt_block(target);
        if !lit {
            self.failed(pos, facing);
            return;
        }
        self.wear_drawn((pos, slot), stack);
        self.smoke(pos, facing);
        let pitch = self.loot.level.next_float() * 0.4 + 0.8;
        let sound = i32::from(SoundEvent::ITEM_FLINTANDSTEEL_USE.id());
        self.play_sound(None, centre(target), sound, BLOCKS_SOURCE, 1.0, pitch);
    }

    /// `ShearDispenseBehavior`: the honeycombs of a full hive, else the fleece of a sheep.
    fn dispense_shears(
        &mut self,
        (pos, slot): Drawn,
        facing: Direction,
        target @ [x, y, z]: [i32; 3],
        stack: &Stack,
    ) {
        let state = self.chunks.block_state(x, y, z);
        let hive = state.filter(|&state| self.empty_hive(target, state));
        if let Some(state) = hive {
            let sound = i32::from(SoundEvent::BLOCK_BEEHIVE_SHEAR.id());
            self.play_sound(None, centre(target), sound, BLOCKS_SOURCE, 1.0, 1.0);
            self.drop_honeycombs(BlockPos { x, y, z }, state, stack);
        } else if !self.shear_in_cell(target, stack) {
            self.failed(pos, facing);
            return;
        }
        self.wear_drawn((pos, slot), stack);
        self.clicked(pos, facing);
    }

    /// Takes the honey of the hive at `target` if it is full. Its bees, which are not made yet,
    /// stay in its entry.
    pub(in crate::game) fn empty_hive(&mut self, target: [i32; 3], state: BlockState) -> bool {
        let hive = matches!(state.block(), Block::BEEHIVE | Block::BEE_NEST);
        if !hive || state.get(properties::HONEY_LEVEL) < Some(5) {
            return false;
        }
        if let Some(empty) = state.set(properties::HONEY_LEVEL, 0) {
            self.chunks.change_block(target, empty, UPDATE_ALL);
        }
        true
    }

    pub(in crate::game) fn drop_honeycombs(
        &mut self,
        pos: BlockPos,
        state: BlockState,
        tool: &Stack,
    ) {
        let context = Context {
            block_state: Some(state),
            tool: Some(Tool {
                item: tool.kind.item,
                enchantments: &[],
            }),
            ..Context::default()
        };
        for stack in self.roll_entity_loot("minecraft:harvest/beehive", None, &context) {
            if self.block_drops() {
                self.pop_resource(pos, stack);
            }
        }
    }

    /// `ChargeRespawnAnchorDispenseBehavior`. False if there is no anchor: the glowstone is
    /// dropped.
    fn charge_anchor(
        &mut self,
        (pos, slot): Drawn,
        facing: Direction,
        target @ [x, y, z]: [i32; 3],
        stack: &Stack,
    ) -> bool {
        let state = self.chunks.block_state(x, y, z);
        let Some(state) = state.filter(|state| state.block() == Block::RESPAWN_ANCHOR) else {
            return false;
        };
        let more = state
            .get(properties::CHARGES)
            .map_or(0, |charges| charges + 1);
        let Some(charged) = state.set(properties::CHARGES, more) else {
            self.failed(pos, facing);
            return true;
        };
        self.chunks.change_block(target, charged, UPDATE_ALL);
        let sound = i32::from(SoundEvent::BLOCK_RESPAWN_ANCHOR_CHARGE.id());
        self.play_sound(None, centre(target), sound, BLOCKS_SOURCE, 1.0, 1.0);
        self.take_drawn(pos, slot, stack);
        self.clicked(pos, facing);
        true
    }

    /// `PlaceBlockDispenseBehavior`: the box is placed, with what it holds. It opens away from
    /// the dispenser over nothing, and up over anything.
    fn dispense_box(
        &mut self,
        (pos, slot): Drawn,
        facing: Direction,
        target @ [x, y, z]: [i32; 3],
        stack: &Stack,
    ) {
        let under = self.chunks.block_state(x, y - 1, z);
        let empty = |block| matches!(block, Block::AIR | Block::CAVE_AIR | Block::VOID_AIR);
        let face = match under.is_some_and(|state| empty(state.block())) {
            true => facing,
            false => Direction::Up,
        };
        if !self.place_dispensed(target, face, stack) {
            self.failed(pos, facing);
            return;
        }
        self.take_drawn(pos, slot, stack);
        self.clicked(pos, facing);
    }

    /// One point of wear for the tool drawn (`hurtAndBreak`, with nobody to hear it break).
    fn wear_drawn(&mut self, drawn: Drawn, stack: &Stack) {
        if let Some(after) = super::super::wear::worn(stack, 1, &mut self.loot.level) {
            let left = match after.count {
                0 => Slot::Empty,
                _ => Slot::Stack(after),
            };
            self.set_slot(drawn, left);
        }
    }

    /// The TNT at `target`, lit and gone from its cell. False if there is none to light.
    fn light_tnt_block(&mut self, target @ [x, y, z]: [i32; 3]) -> bool {
        let state = self.chunks.block_state(x, y, z);
        if self.chunks.tnt_inert || state.is_none_or(|state| state.block() != Block::TNT) {
            return false;
        }
        self.prime_tnt(target);
        self.chunks
            .change_block(target, Block::AIR.default_state(), UPDATE_ALL);
        true
    }

    /// The slot drawn holds `stack`, of which one has become `new`: `new` takes its place if it
    /// was the last, and otherwise goes where it fits, or out (`consumeWithRemainder`).
    fn leave_behind(&mut self, (pos, slot): Drawn, facing: Direction, stack: &Stack, new: Stack) {
        if stack.count == 1 {
            self.set_slot((pos, slot), Slot::Stack(new));
            return;
        }
        self.take_drawn(pos, slot, stack);
        let reach = self.reach(pos, Direction::Up).ok().flatten();
        let kept = reach.map_or(0, |reach| self.insert(reach, &new, 1));
        if kept == 0 {
            self.spit(pos, facing, new);
            self.level_event(CLICK, pos, 0);
            self.smoke(pos, facing);
        }
    }
}
