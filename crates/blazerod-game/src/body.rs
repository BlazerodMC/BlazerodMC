//! The box of an entity and how `Entity.move` takes it through the blocks: items, experience
//! orbs and creatures.

use blazerod_data::synced::TAGS;
use blazerod_data::{Block, BlockState, properties};
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use crate::collision::{BlockView, Bounds, Collider, Mover};
use crate::game::{FENCES, WALLS_AND_GATES, block_tagged};

/// `getAirDrag`, of both.
pub(crate) const AIR_DRAG: f32 = 0.98;

#[derive(Debug, Clone)]
pub struct Body {
    half_width: f64,
    height: f64,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub on_ground: bool,
    /// The ticks before a portal takes it again.
    pub(crate) portal_cooldown: i32,
    /// Where the last look at the portals left it: what it crossed since is seen too.
    pub(crate) portal_from: Option<[f64; 3]>,
    /// The portal cell it has touched: it waits, still, to be taken through.
    pub(crate) held: Option<[i32; 3]>,
    pub(crate) horizontal_collision: bool,
    pub(crate) vertical_collision: bool,
    pub(crate) fall_distance: f64,
    /// The block that carries it (`mainSupportingBlockPos`).
    supporting: Option<[i32; 3]>,
    on_ground_no_blocks: bool,
    /// Bounced: the announcement interval starts over (`syncPosition`).
    pub(crate) sync_position: bool,
    /// A `LivingEntity`: it steps up and bounces with the whole restitution of a block.
    living: bool,
    /// `maxUpStep`.
    pub(crate) step: f32,
}

/// `maxUpStep` of a creature (`STEP_HEIGHT`).
const STEP: f32 = 0.6;

impl Body {
    pub(crate) fn new(width: f64, height: f64, position: [f64; 3], velocity: [f64; 3]) -> Self {
        Self {
            half_width: width / 2.0,
            height,
            position,
            velocity,
            on_ground: false,
            portal_cooldown: 0,
            portal_from: None,
            held: None,
            horizontal_collision: false,
            vertical_collision: false,
            fall_distance: 0.0,
            supporting: None,
            on_ground_no_blocks: false,
            sync_position: false,
            living: false,
            step: 0.0,
        }
    }

    /// The body of a creature.
    pub(crate) fn alive(width: f64, height: f64, position: [f64; 3], velocity: [f64; 3]) -> Self {
        let body = Self::new(width, height, position, velocity);
        Self {
            living: true,
            step: STEP,
            ..body
        }
    }

    /// `setDeltaMovement` for a push: a velocity which is not finite is not taken.
    pub(crate) fn push_to(&mut self, velocity: [f64; 3]) {
        if velocity.iter().all(|v| v.is_finite()) {
            self.velocity = velocity;
        }
    }

    pub(crate) fn living(&self) -> bool {
        self.living
    }

    pub(crate) fn resize(&mut self, width: f64, height: f64) {
        self.half_width = width / 2.0;
        self.height = height;
    }

    pub(crate) fn half_width(&self) -> f64 {
        self.half_width
    }

    pub(crate) fn height(&self) -> f64 {
        self.height
    }

    #[must_use]
    pub fn bounds(&self) -> Bounds {
        let [x, y, z] = self.position;
        Bounds {
            min: [x - self.half_width, y, z - self.half_width],
            max: [x + self.half_width, y + self.height, z + self.half_width],
        }
    }

    pub(crate) fn mover(&self) -> Mover {
        Mover {
            bottom: self.position[1],
            sneaking: false,
            snowshoes: false,
            fall_distance: self.fall_distance,
        }
    }

    /// `getOnPos`: the cell `offset` below the feet, in the column of the one that carries.
    pub(crate) fn below(&self, offset: f32) -> [i32; 3] {
        let [x, y, z] = self.position;
        let [below_x, below_y, below_z] = cell([x, y - f64::from(offset), z]);
        match self.supporting {
            Some([x, _, z]) => [x, below_y, z],
            None => [below_x, below_y, below_z],
        }
    }

    /// [`Self::below`] as `getOnPos` answers where it matters that a block is higher than its
    /// cell: the fence, wall or gate which carries it is what it stands on, not the air above.
    pub(crate) fn on_pos(&self, world: &impl BlockView, offset: f32) -> [i32; 3] {
        let Some(carrying) = self.supporting else {
            return self.below(offset);
        };
        let block = state_at(world, carrying).block();
        let tall =
            block_tagged(block, WALLS_AND_GATES) || (offset <= 0.5 && block_tagged(block, FENCES));
        if offset <= 1.0e-5 || tall {
            carrying
        } else {
            self.below(offset)
        }
    }

    /// `moveTowardsClosestSpace`, from the middle of the box.
    pub(crate) fn leave_block(&mut self, world: &impl BlockView, random: &mut LegacyRandom) {
        let [x, y, z] = self.position;
        let from = [x, (y + (y + self.height)) / 2.0, z];
        let at = cell(from);
        // North, south, west, east, up: axis and step.
        let sides = [(2, -1), (2, 1), (0, -1), (0, 1), (1, 1)];
        let (mut axis, mut step, mut closest) = (1, 1, f64::MAX);
        for (side, by) in sides {
            let mut next = at;
            next[side] += by;
            if state_at(world, next).collision_grid().full_block {
                continue;
            }
            let inside = from[side] - f64::from(at[side]);
            let distance = if by > 0 { 1.0 - inside } else { inside };
            if distance < closest {
                (axis, step, closest) = (side, by, distance);
            }
        }
        let speed = random.next_float() * 0.2 + 0.1;
        self.velocity = self.velocity.map(|v| v * 0.75);
        self.velocity[axis] = f64::from(step as f32 * speed);
    }

    /// `Entity.move`: returns the height covered.
    pub(crate) fn travel(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        stuck: bool,
        gravity: f64,
    ) -> f64 {
        let wanted = self.velocity;
        if stuck {
            // `noPhysics`: straight through, and what the last movement touched stays.
            self.position = [0, 1, 2].map(|a| self.position[a] + wanted[a]);
            self.horizontal_collision = false;
            self.vertical_collision = false;
            return wanted[1];
        }
        let mover = self.mover();
        let step = self.step;
        let bounds = self.bounds();
        let out = collider.movement(world, mover, bounds, wanted, self.on_ground, step);
        if out.applies {
            self.position = [0, 1, 2].map(|a| self.position[a] + out.movement[a]);
        }
        let blocked = |a: usize| (out.movement[a] - wanted[a]).abs() >= f64::from(1.0e-5_f32);
        let (x, z) = (blocked(0), blocked(2));
        self.horizontal_collision = x || z;
        self.vertical_collision = out.vertical_collision;
        self.on_ground = out.collision_below;
        self.find_support(world, collider, out.movement);
        let effect = state_at(world, self.below(0.2));
        if out.vertical_collision || self.horizontal_collision {
            self.bounce(effect, [x, z], out.movement[1], gravity);
        }
        let factor = f64::from(self.speed_factor(world));
        self.velocity[0] *= factor;
        self.velocity[2] *= factor;
        if out.applies { out.movement[1] } else { 0.0 }
    }

    /// `Entity.move` by a piston: the body goes as far as the blocks let it, its velocity left
    /// as it is.
    pub(crate) fn shove(&mut self, world: &impl BlockView, collider: &mut Collider, by: [f64; 3]) {
        let step = self.step;
        let (mover, bounds) = (self.mover(), self.bounds());
        let out = collider.movement(world, mover, bounds, by, self.on_ground, step);
        if out.applies {
            self.position = [0, 1, 2].map(|a| self.position[a] + out.movement[a]);
        }
        self.on_ground = out.collision_below;
        self.find_support(world, collider, out.movement);
    }

    /// `checkSupportingBlock`.
    fn find_support(&mut self, world: &impl BlockView, collider: &mut Collider, by: [f64; 3]) {
        if !self.on_ground {
            self.on_ground_no_blocks = false;
            self.supporting = None;
            return;
        }
        let mut area = self.bounds();
        area.max[1] = area.min[1];
        area.min[1] -= 1.0e-6;
        let mover = self.mover();
        let mut found = collider.supporting(world, mover, area, self.position);
        if found.is_some() || self.on_ground_no_blocks {
            self.supporting = found;
        } else {
            let back = area.moved([-by[0], 0.0, -by[2]]);
            found = collider.supporting(world, mover, back, self.position);
            self.supporting = found;
        }
        self.on_ground_no_blocks = found.is_none();
    }

    /// `restituteMovementAfterCollisions`: with no bounciness of its own, an entity only bounces
    /// off what is below it.
    fn bounce(&mut self, effect: BlockState, [x, z]: [bool; 2], covered: f64, gravity: f64) {
        let [vx, vy, vz] = self.velocity;
        if x {
            self.velocity[0] = -vx * 0.0;
        }
        if z {
            self.velocity[2] = -vz * 0.0;
        }
        if !self.vertical_collision {
            return;
        }
        let below = self.on_ground;
        let restitution = if below && -vy > gravity && !suppresses_bounce(effect.block()) {
            let factor = if self.living { 1.0 } else { 0.8 };
            f64::from(effect.block().bounce_restitution() * factor)
        } else {
            0.0
        };
        let (mut compensation, mut drag) = (0.0, 1.0);
        if restitution > 0.0 {
            let portion = covered / vy;
            compensation = portion * gravity;
            drag = 1.0 + portion * (f64::from(AIR_DRAG) - 1.0);
            self.sync_position = true;
        }
        self.velocity[1] = (compensation - vy) * drag * restitution;
    }

    /// `getBlockSpeedFactor`.
    fn speed_factor(&self, world: &impl BlockView) -> f32 {
        let here = state_at(world, cell(self.position)).block();
        let factor = here.speed_factor();
        if matches!(here, Block::WATER | Block::BUBBLE_COLUMN) || factor != 1.0 {
            factor
        } else {
            state_at(world, self.below(0.999_999))
                .block()
                .speed_factor()
        }
    }

    /// `SlimeBlock.stepOn`, the only one that moves an item.
    pub(crate) fn step_on(&mut self, world: &impl BlockView, stuck: bool) {
        if !stuck {
            self.ride_columns(world);
        }
        let speed = self.velocity[1].abs();
        let slime = || state_at(world, self.below(0.2)).block() == Block::SLIME_BLOCK;
        if !stuck && self.on_ground && speed < 0.1 && slime() {
            let scale = 0.4 + speed * 0.2;
            self.velocity[0] *= scale;
            self.velocity[2] *= scale;
        }
    }

    /// `BubbleColumnBlock.entityInside`: a column carries up or drags down what moves here, by
    /// each of its cells the box meets; harder at its surface. A player's client does its own.
    fn ride_columns(&mut self, world: &impl BlockView) {
        let bounds = self.bounds().shrunk();
        let [low, high] = [bounds.min, bounds.max].map(cell);
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                for z in low[2]..=high[2] {
                    let state = state_at(world, [x, y, z]);
                    if state.block() != Block::BUBBLE_COLUMN {
                        continue;
                    }
                    let above = state_at(world, [x, y + 1, z]);
                    let surface = above.collision_shape().is_empty() && above.fluid_amount() == 0;
                    let rise = self.velocity[1];
                    self.velocity[1] = match (state.get(properties::DRAG) == Some(true), surface) {
                        (true, true) => (rise - 0.03).max(-0.9),
                        (false, true) => (rise + 0.1).min(1.8),
                        (true, false) => (rise - 0.03).max(-0.3),
                        (false, false) => (rise + 0.06).min(0.7),
                    };
                    if !surface {
                        self.fall_distance = 0.0;
                    }
                }
            }
        }
    }

    /// The fall distance, which only powder snow reads.
    pub(crate) fn fall(&mut self, covered: f64) {
        if covered < 0.0 {
            self.fall_distance -= covered;
        }
        if self.on_ground {
            self.fall_distance = 0.0;
        }
    }
}

pub(crate) fn cell(position: [f64; 3]) -> [i32; 3] {
    position.map(|c| c.floor() as i32)
}

pub(crate) fn state_at(world: &impl BlockView, [x, y, z]: [i32; 3]) -> BlockState {
    let air = Block::AIR.default_state();
    world.block_state(x, y, z).unwrap_or(air)
}

/// The tag `suppresses_bounce`.
fn suppresses_bounce(block: Block) -> bool {
    TAGS.iter()
        .filter(|registry| registry.registry == Block::REGISTRY.name)
        .flat_map(|registry| registry.tags)
        .any(|(name, ids)| *name == "minecraft:suppresses_bounce" && ids.contains(&block.id()))
}
