//! A player who goes to another dimension (`ServerPlayer.teleport`), and what is looked for
//! among the players of all of them.
//!
//! Who is in a dimension is with it ([`super::level`]): what comes for a player is run with
//! their dimension in the fields, and what is the server's goes to [`Game::everyone`].

use std::collections::BTreeMap;

use blazerod_data::synced::DIMENSION_TYPE;
use blazerod_protocol::VarInt;
use blazerod_protocol::common::clientbound::PostEffects;
use blazerod_protocol::play::clientbound as packets;
use blazerod_protocol::{List, play::Clientbound};

use super::level::Level;
use super::visibility::Body;
use super::{CLIENT_LOAD_TIMEOUT, Game, LEVELS, Playing, track};

/// A change of dimension asked for, made once what asked it is done.
#[derive(Debug, Clone, Copy)]
pub(super) struct Travel {
    pub(super) id: i32,
    /// The rank in [`LEVELS`] of where to, which is open.
    pub(super) to: usize,
    /// Where they are put, and their yaw and pitch. `None` for one who is dead and goes back
    /// to respawn: nothing is told of it.
    pub(super) place: Option<([f64; 3], [f32; 2])>,
    /// Through a Nether portal, which turns them by so much.
    pub(super) portal: Option<f32>,
    /// Brought by their ender pearl, which hurts them on arrival.
    pub(super) pearl: bool,
}

/// Every player, those of the dimension in the fields first. A function of the two fields,
/// for the rest of the game to be borrowed beside it.
pub(super) fn everyone_mut<'a>(
    here: &'a mut BTreeMap<i32, Playing>,
    others: &'a mut [Level],
) -> impl Iterator<Item = (i32, &'a mut Playing)> {
    let others = others.iter_mut().flat_map(|level| level.players.iter_mut());
    here.iter_mut().chain(others).map(|(&id, p)| (id, p))
}

impl Game {
    /// Every player, in the order of the list of their dimension, the one in the fields first.
    pub(super) fn everyone(&self) -> impl Iterator<Item = (i32, &Playing)> {
        let others = self.others.iter().flat_map(|level| {
            let ids = level.listed.iter();
            ids.filter_map(|&id| level.players.get(&id).map(|playing| (id, playing)))
        });
        self.listed().chain(others)
    }

    /// The dimension of the player `id`, if it is not the one in the fields.
    pub(super) fn elsewhere(&self, id: i32) -> Option<usize> {
        let level = self.others.iter().find(|level| {
            level.players.contains_key(&id) || level.entities.store.index(id).is_some()
        });
        level.map(|level| level.dimension)
    }

    /// Runs `run` for the dimension in the fields, then for each other one which is open.
    pub(super) fn each_level(&mut self, mut run: impl FnMut(&mut Self)) {
        run(self);
        for dimension in self.other_levels() {
            self.in_level(dimension, &mut run);
        }
    }

    /// The id of the type of the dimension in the fields, which has its name.
    pub(super) fn dimension_type(&self) -> i32 {
        // The registry is generated: the three are always in it.
        let id = DIMENSION_TYPE.registry.id(LEVELS[self.dimension]);
        id.map_or(0, Into::into)
    }

    /// Makes the changes of dimension which were asked for.
    pub(super) fn apply_travels(&mut self) {
        for travel in std::mem::take(&mut self.travels) {
            let from = match self.elsewhere(travel.id) {
                Some(from) => from,
                None => self.dimension,
            };
            if from == travel.to {
                continue;
            }
            let id = travel.id;
            // Who died meanwhile stays.
            let dead = |game: &mut Game| {
                let playing = game.players.get(&id);
                playing.is_some_and(|playing| playing.player.health <= 0.0)
            };
            if travel.place.is_some() && self.in_level(from, dead) != Some(false) {
                continue;
            }
            let left = self.in_level(from, |game| game.depart(id)).flatten();
            let Some(playing) = left else { continue };
            let left_at = playing.player.position;
            // Who was asked to it is open: checked when asked, and nothing closes between.
            self.in_level(travel.to, |game| {
                game.arrive(id, playing, travel.place, travel.portal);
                // The dead who go back to respawn have not changed dimension.
                if travel.place.is_some() {
                    game.changed_dimension(id, from, left_at);
                }
                if travel.pearl {
                    game.hurt_by_pearl_across(id);
                }
            });
        }
    }

    /// Takes the player `id` out of the dimension in the fields, as they are to enter
    /// another: nobody there sees them any more.
    pub(super) fn depart(&mut self, id: i32) -> Option<Playing> {
        if self.players.get(&id)?.player.health <= 0.0 {
            // A dead body is buried where it fell.
            if !self.players.get(&id)?.death.buried {
                self.bury(id);
            }
        } else {
            self.wake(id, true);
        }
        self.get_off(id);
        let mut playing = self.players.remove(&id)?;
        self.listed.retain(|&other| other != id);
        playing.chunks.leave();
        if !playing.death.buried {
            self.tickets.remove_player(playing.ticket);
        }
        self.hide(id);
        let bars = self.forget_viewer(id);
        playing.out.extend(bars);
        self.drop_carried(&mut playing);
        self.leave_containers(&mut playing);
        playing.mining = Default::default();
        playing.using = None;
        Some(playing)
    }

    /// Puts into the dimension in the fields a player who left another (`ServerPlayer.
    /// teleport`).
    pub(super) fn arrive(
        &mut self,
        id: i32,
        mut playing: Playing,
        place: Option<([f64; 3], [f32; 2])>,
        portal: Option<f32>,
    ) {
        let name = blazerod_protocol::Identifier::parse(LEVELS[self.dimension]);
        if let Ok(name) = name {
            playing.player.dimension = name;
        }
        playing.player.kept_place = None;
        let Some((position, [yaw, pitch])) = place else {
            // The dead have no chunk, no ticket and no body.
            self.players.insert(id, playing);
            self.listed.push(id);
            return;
        };
        let player = &mut playing.player;
        player.position = position;
        (player.yaw, player.pitch) = (yaw, pitch);
        player.motion = [0.0; 3];
        player.on_ground = false;
        player.fall_distance = 0.0;
        playing.travel.restart(position);
        playing.loading = CLIENT_LOAD_TIMEOUT;
        playing.vitals = None;
        playing.experience_sent = None;
        let inventory = playing.player.inventory();
        playing.body = Body::new(id, &playing.player, &playing.client, &inventory);
        let content = inventory.content();
        let slot = playing.player.selected_slot;
        let dimension_type = self.dimension_type();
        playing.send(&Clientbound::Respawn(packets::Respawn {
            spawn: playing
                .player
                .spawn_info(dimension_type, self.noise_sea_level),
            // Attributes and entity data are kept.
            data_to_keep: 3,
        }));
        self.send_difficulty(&mut playing);
        self.send_permissions(id, &mut playing);
        match portal {
            Some(turn) => playing.arrive_by_portal(turn),
            None => playing.teleport(),
        }
        playing.send_abilities();
        self.level_info(&mut playing);
        if let Ok((content, stripped)) = content {
            playing.body.equipment.sent(stripped);
            playing.out.push(content);
        }
        playing.send(&Clientbound::SetHeldSlot(packets::SetHeldSlot {
            slot: VarInt(slot.into()),
        }));
        playing.send(&Clientbound::PostEffects(PostEffects {
            post_effects: List(Vec::new()),
        }));
        playing.ticket = playing.chunk_pos();
        self.tickets.add_player(playing.ticket);
        track(&mut playing, self.rules.view_distance, &mut self.tickets);
        self.players.insert(id, playing);
        self.listed.push(id);
        self.send_effects(id);
        self.show_newcomer(id);
    }
}

#[cfg(test)]
mod tests;
