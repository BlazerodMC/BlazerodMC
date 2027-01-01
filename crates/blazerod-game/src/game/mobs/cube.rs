//! What a cube is heard to do, the blow of one which is against a player, and the smaller ones
//! a large one leaves behind (`AbstractCubeMob.remove`).

use blazerod_data::SoundEvent;
use blazerod_worldgen::random::RandomSource;

use super::super::Game;
use crate::entities::Entity;
use crate::mob::{CubeNews, Mob};

impl Game {
    pub(super) fn cube_news(&mut self, id: i32, news: CubeNews) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (tiny, magma) = (mob.tiny(), mob.magma());
        let choose = |small, large| if tiny { small } else { large };
        let (sound, pitch) = match news {
            CubeNews::Jumped(pitch) if magma => (SoundEvent::ENTITY_MAGMA_CUBE_JUMP, pitch),
            CubeNews::Jumped(pitch) => {
                let small = SoundEvent::ENTITY_SLIME_JUMP_SMALL;
                (choose(small, SoundEvent::ENTITY_SLIME_JUMP), pitch)
            }
            CubeNews::Landed(pitch) if magma => {
                let small = SoundEvent::ENTITY_MAGMA_CUBE_SQUISH_SMALL;
                (choose(small, SoundEvent::ENTITY_MAGMA_CUBE_SQUISH), pitch)
            }
            CubeNews::Landed(pitch) => {
                let small = SoundEvent::ENTITY_SLIME_SQUISH_SMALL;
                (choose(small, SoundEvent::ENTITY_SLIME_SQUISH), pitch)
            }
            CubeNews::Touches(player) => {
                if self.players.contains_key(&player) {
                    self.strike_player(id, player);
                }
                return;
            }
        };
        let volume = self.mobs().get(id).map_or(0.0, Mob::volume);
        self.cube_sound(id, sound, (volume, pitch));
    }

    /// The sound of a blow which landed.
    pub(super) fn squelch(&mut self, id: i32) {
        let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
            return;
        };
        let random = &mut mob.ai.random;
        let pitch = (random.next_float() - random.next_float()) * 0.2 + 1.0;
        self.cube_sound(id, SoundEvent::ENTITY_SLIME_ATTACK, (1.0, pitch));
    }

    fn cube_sound(&mut self, id: i32, sound: SoundEvent, heard: (f32, f32)) {
        let Some(mob) = self.mobs().get(id) else {
            return;
        };
        let (at, source) = (mob.position, mob.species.category.sound_source());
        self.creature_sound(id, at, i32::from(sound.id()), source, heard);
    }

    /// The cubes of half its size which one leaves where its body goes, two to four.
    pub(in crate::game) fn split_cubes(&mut self, gone: &[i32]) {
        for &id in gone {
            let Some(mob) = self.entities.store.get_mut::<Mob>(id) else {
                continue;
            };
            let Some(size) = mob.cube_size().filter(|&size| size > 1 && mob.dead()) else {
                continue;
            };
            let (species, at) = (mob.species, mob.position);
            let passed = mob.passed_on();
            let apart = mob.dimensions()[0] / 2.0;
            let count = 2 + mob.ai.random.next_int_bounded(3);
            for one in 0..count {
                let east = ((one % 2) as f32 - 0.5) * apart;
                let south = ((one / 2) as f32 - 0.5) * apart;
                let Some(parent) = self.entities.store.get_mut::<Mob>(id) else {
                    return;
                };
                let yaw = parent.ai.random.next_float() * 360.0;
                let [x, y, z] = at;
                let place = [x + f64::from(east), y + 0.5, z + f64::from(south)];
                let uuid = self.random_uuid();
                self.last_entity_id += 1;
                let mut child = Mob::new(species, self.last_entity_id, uuid, place);
                child.set_size(i32::from(size) / 2);
                (child.yaw, child.head_yaw) = (yaw, yaw);
                child.take_over(&passed);
                self.add_entity(Entity::from(child));
            }
        }
    }
}
