//! What a shulker does of its own (`Shulker`): it sits in a cell on the face of a block, opens
//! its shell now and then, and is somewhere else when it has to be.

use blazerod_data::{Block, EntityType, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_worldgen::random::RandomSource;

use super::harm::Harm;
use super::{Mob, tagged};
use crate::block::Direction;
use crate::body::state_at;
use crate::collision::{BlockView, Bounds, Collider, Mover};

const NO_TELEPORT: &str = "minecraft:shulker_does_not_teleport_to";
/// `COVERED_ARMOR_MODIFIER`.
const COVERED: &str = "minecraft:covered";
const COVER: f64 = 20.0;
/// `PEEK_PER_TICK`.
const LID_STEP: f32 = 0.05;
/// No colour of its own.
pub(crate) const NO_COLOR: i8 = 16;
/// `MAX_TELEPORT_DISTANCE`.
const FAR: i32 = 8;
const FACES: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

#[derive(Debug, Clone)]
pub(crate) struct Shell {
    /// The face it holds on by: the number of a `Direction`.
    pub(crate) face: u8,
    /// How far open it is to be, in hundredths, and how far it is.
    pub(crate) peek: i8,
    lid: f32,
    pub(crate) color: i8,
    /// The askings before it shuts again, while it peeks.
    pub(super) time: i32,
    /// The cell it was in at the last tick.
    cell: Option<[i32; 3]>,
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            face: 0,
            peek: 0,
            lid: 0.0,
            color: NO_COLOR,
            time: 0,
            cell: None,
        }
    }
}

impl Shell {
    /// `AttachFace`, `Peek` and `Color` of a file, which may hold anything.
    pub(super) fn load(&mut self, tag: impl Fn(&str) -> Option<i64>) {
        let face = tag("AttachFace").and_then(|face| u8::try_from(face).ok());
        self.face = face
            .filter(|&face| usize::from(face) < FACES.len())
            .unwrap_or(0);
        let byte = |key| tag(key).and_then(|value| i8::try_from(value).ok());
        self.peek = byte("Peek").unwrap_or(0).clamp(0, 100);
        self.color = byte("Color")
            .filter(|color| (0..=NO_COLOR).contains(color))
            .unwrap_or(NO_COLOR);
        self.lid = f32::from(self.peek) * 0.01;
    }

    /// `getPhysicalPeek`: how far beyond its block the lid reaches.
    pub(crate) fn reach(&self) -> f32 {
        0.5 - ((0.5 + self.lid) * std::f32::consts::PI).sin() * 0.5
    }

    pub(crate) fn face(&self) -> Direction {
        FACES[usize::from(self.face).min(FACES.len() - 1)]
    }
}

/// The box of one which sits in `cell` on `face`, its lid open by all it can be.
fn opened([x, y, z]: [i32; 3], face: Direction) -> Bounds {
    let mut bounds = Bounds {
        min: [x, y, z].map(f64::from),
        max: [x + 1, y + 1, z + 1].map(f64::from),
    };
    // It grows away from what it holds on to.
    let away = face.opposite().from([0; 3]);
    for a in 0..3 {
        bounds.min[a] += f64::from(away[a].min(0));
        bounds.max[a] += f64::from(away[a].max(0));
        bounds.min[a] += 1.0e-6;
        bounds.max[a] -= 1.0e-6;
    }
    bounds
}

/// `canStayAt`.
fn holds(world: &impl BlockView, collider: &mut Collider, cell: [i32; 3], face: Direction) -> bool {
    if state_at(world, cell).block() != Block::AIR {
        return false;
    }
    let [x, y, z] = face.from(cell);
    // The whole face of the neighbour which looks at it.
    let toward = face.opposite() as u32;
    let sturdy = world
        .block_state(x, y, z)
        .is_some_and(|state| state.sturdy_faces() >> (toward * 3) & 1 != 0);
    sturdy && !collider.touches(world, Mover::default(), opened(cell, face))
}

fn face_for(world: &impl BlockView, collider: &mut Collider, cell: [i32; 3]) -> Option<u8> {
    (0..FACES.len() as u8).find(|&face| holds(world, collider, cell, FACES[usize::from(face)]))
}

impl Mob {
    pub(crate) fn is_shulker(&self) -> bool {
        self.species.kind == EntityType::SHULKER
    }

    /// Whether its shell is shut.
    pub(crate) fn closed(&self) -> bool {
        self.shell.peek == 0
    }

    fn in_cell(&self) -> [i32; 3] {
        let [x, y, z] = self.position;
        [x.floor(), (y + 0.5).floor(), z.floor()].map(|c| c as i32)
    }

    /// `setRawPeekAmount`: covered, it has twenty more armour.
    pub(crate) fn set_peek(&mut self, peek: i8) {
        let armor = ("minecraft:armor", self.species.armor);
        self.remove_modifier(armor.0, COVERED);
        let sound = if peek == 0 {
            self.add_modifier(armor, COVERED, COVER, "add_value");
            SoundEvent::ENTITY_SHULKER_CLOSE
        } else {
            SoundEvent::ENTITY_SHULKER_OPEN
        };
        self.noise(sound, 1.0, 1.0);
        self.shell.peek = peek;
    }

    /// `ShulkerPeekGoal.start`: one to three seconds, asked every other tick.
    pub(super) fn start_peek(&mut self) {
        let seconds = 1 + self.ai.random.next_int_bounded(3);
        self.shell.time = (20 * seconds + 1) / 2;
        self.set_peek(30);
    }

    /// Its tick, before its goals: into the middle of its cell, onto a face which holds, and
    /// the lid a step on its way.
    pub(super) fn tick_shell(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        min_y: i32,
    ) {
        // One which sits in a vehicle goes with it.
        if self.vehicle.is_none() {
            let cell = self.in_cell();
            let [x, y, z] = cell.map(f64::from);
            self.body.position = [x + 0.5, y, z + 0.5];
            if self.shell.cell.is_some_and(|last| last != cell) {
                self.shell.peek = 0;
            }
            self.shell.cell = Some(cell);
            let face = self.shell.face();
            if !holds(world, collider, cell, face) {
                match face_for(world, collider, cell) {
                    Some(face) => self.shell.face = face,
                    None => {
                        self.teleport_shell(world, collider, min_y);
                    }
                }
            }
        }
        let wanted = f32::from(self.shell.peek) * 0.01;
        let lid = self.shell.lid;
        self.shell.lid = match wanted > lid {
            true => wanted.min(lid + LID_STEP),
            false => wanted.max(lid - LID_STEP),
        };
        let [width, height, _] = self.dimensions();
        self.body.resize(width.into(), height.into());
    }

    /// `teleportSomewhere`: five tries at a cell within eight where it can hold on.
    pub(crate) fn teleport_shell(
        &mut self,
        world: &impl BlockView,
        collider: &mut Collider,
        min_y: i32,
    ) -> bool {
        if self.no_ai || self.dead() {
            return false;
        }
        let from = self.in_cell();
        let border = world.border();
        for _ in 0..5 {
            let random = &mut self.ai.random;
            let target = from.map(|c| c + random.next_int_bounded(2 * FAR + 1) - FAR);
            let [x, _, z] = target.map(f64::from);
            let inside = border.is_none_or(|[west, north, east, south]| {
                (west..east).contains(&x) && (north..south).contains(&z)
            });
            let empty = world
                .block_state(target[0], target[1], target[2])
                .is_some_and(|state| state.block() == Block::AIR);
            if target[1] <= min_y || !empty || !inside {
                continue;
            }
            let Some(face) = face_for(world, collider, target) else {
                continue;
            };
            let on = state_at(world, FACES[usize::from(face)].from(target));
            if tagged(on.block(), NO_TELEPORT) {
                continue;
            }
            self.shell.face = face;
            self.noise(SoundEvent::ENTITY_SHULKER_TELEPORT, 1.0, 1.0);
            let [x, y, z] = target.map(f64::from);
            self.body.position = [x + 0.5, y, z + 0.5];
            (self.shell.peek, self.shell.cell) = (0, Some(target));
            self.harms.push(Harm::Jumped(from));
            return true;
        }
        false
    }

    /// `AttachFace`, `Peek` and `Color`, as they are saved.
    pub(super) fn shell_tags(&self) -> [(&'static str, Tag); 3] {
        [
            ("AttachFace", Tag::Byte(self.shell.face as i8)),
            ("Peek", Tag::Byte(self.shell.peek)),
            ("Color", Tag::Byte(self.shell.color)),
        ]
    }
}

#[cfg(test)]
mod tests;
