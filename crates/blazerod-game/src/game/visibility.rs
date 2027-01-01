//! Players see each other. Observable rules (`server/level/ChunkMap`, `ServerPlayer`):
//! - a player is seen when their chunk has been sent to us, they are within horizontal range (the
//!   tracking range, at most our view distance) and they are not a spectator, unless we are one
//!   too;
//! - this is re-examined for both when one arrives and on each accepted movement of either; a
//!   departure is signaled to those who saw them;
//! - head, pose, arm and invisibility follow at the end of the player's tick.
//!
//! A packet is encoded once and its body shared among those receiving it.

use blazerod_data::EntityType;
use blazerod_protocol::common::serverbound::{ClientInformation, MainHand};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::entity::{
    EntityValue, Hand, Pose, RemoveEntities, SetEntityMotion, SwingAnimation, SwingKind,
};
use blazerod_protocol::play::serverbound::PlayerCommandAction;
use blazerod_protocol::{List, VarInt};
use blazerod_world::save::GameType;

use super::effects;
use super::equipment::Equipment;
use super::posture::Wet;
use super::{Game, Out, Playing, encoded};
use crate::chunk_view::player_view_distance;
use crate::entity_data::{
    ABSORPTION, AIR, Attributes, CUSTOMISATION, FLAGS, FROZEN, HEALTH, MAIN_HAND, SCORE, SPRINT,
    SyncedData,
};
use crate::inventory::Inventory;
use crate::mirror::{Mirror, State, Update, lp};
use crate::player::Player;
use blazerod_worldgen::mth::{cos, sin};

/// `EntityTypes.PLAYER`: `clientTrackingRange(32)` in blocks and `updateInterval(2)`.
const TRACKING_RANGE: i32 = 32 * 16;
const UPDATE_INTERVAL: u32 = 2;
/// Who sees whom is looked for among all the players once those around are one in this many.
const NEAR_SHARE: usize = 2;
/// `SwingAnimation.DEFAULT`. A use still swings by it: only attacks read their item (#73).
pub(super) const SWING_DURATION: u32 = 6;
/// A swing of an arm, as the others see it.
#[derive(Debug, Clone, Copy)]
pub(super) struct Swing {
    hand: Hand,
    kind: SwingKind,
    duration: u32,
}

/// Default jump strength (`Attributes.JUMP_STRENGTH`).
const JUMP_POWER: f32 = 0.42;

/// What a player shows to others, and what they know of it.
#[derive(Debug)]
pub(super) struct Body {
    mirror: Mirror,
    pub(super) data: SyncedData,
    pub(super) attributes: Attributes,
    pub(super) equipment: Equipment,
    /// Tracks the yaw at the end of each of the player's ticks.
    head_yaw: f32,
    /// The velocity the server keeps (`deltaMovement`).
    pub(super) velocity: [f64; 3],
    /// The pose of the last tick, which determines the box.
    pub(super) pose: Pose,
    pub(super) wet: Wet,
    pub(super) pushed: bool,
    /// `syncVelocity`: a hit has the velocity told to everyone, the player included.
    pub(super) hurt_marked: bool,
    /// Ticks since the last accepted arm swing.
    since_swing: u32,
    /// The duration of the latest accepted swing, before the effects.
    pub(super) swing_length: u32,
    /// The ticks of a swing during which another is refused: half of it.
    pub(super) swing_hold: u32,
    /// An accepted arm swing, to be shown.
    pub(super) swung: Option<Swing>,
    /// A movement packet accepted since the last tracking update.
    pub(super) moved: bool,
    /// The spawn packets, until the next announcement.
    pub(super) appearance: Option<Vec<Out>>,
}

fn state(player: &Player, head_yaw: f32, velocity: [f64; 3], pushed: bool) -> State {
    State {
        position: player.position,
        yaw: player.yaw,
        pitch: player.pitch,
        head_yaw,
        on_ground: player.on_ground,
        velocity,
        pushed,
        sync_position: false,
        collided: [false; 2],
        exact: false,
    }
}

impl Body {
    /// `setDeltaMovement` for a push: a velocity which is not finite is not taken.
    pub(super) fn push_to(&mut self, velocity: [f64; 3]) {
        if velocity.iter().all(|v| v.is_finite()) {
            self.velocity = velocity;
        }
    }

    pub(super) fn new(
        id: i32,
        player: &Player,
        client: &ClientInformation,
        inventory: &Inventory,
    ) -> Self {
        let mut initial = vec![
            (HEALTH, EntityValue::Float(player.health)),
            (MAIN_HAND, EntityValue::HumanoidArm(client.main_hand)),
            (
                CUSTOMISATION,
                EntityValue::Byte(client.model_customisation as i8),
            ),
            (SCORE, EntityValue::Int(player.score)),
            (AIR, EntityValue::Int(player.air)),
            (FROZEN, EntityValue::Int(player.ticks_frozen)),
            (ABSORPTION, EntityValue::Float(player.absorption)),
        ];
        initial.extend(effects::values(player));
        let set = effects::flags(player).into_iter().filter(|flag| flag.1);
        let flags = set.fold(0, |flags, flag| flags | flag.0);
        initial.push((FLAGS, EntityValue::Byte(flags as i8)));
        let data = SyncedData::new(initial);
        let mut attributes = Attributes::new(player.abilities.walking_speed, player.loaded());
        attributes.refresh(player);
        // The entry teleport cancels the velocity read.
        let now = state(player, player.yaw, [0.0; 3], false);
        Self {
            mirror: Mirror::new(id, UPDATE_INTERVAL, &now),
            data,
            attributes,
            equipment: Equipment::new(inventory, player.selected_slot),
            head_yaw: player.yaw,
            velocity: [0.0; 3],
            pose: Pose::Standing,
            wet: Wet::default(),
            pushed: false,
            hurt_marked: false,
            since_swing: u32::MAX,
            swing_length: SWING_DURATION,
            swing_hold: SWING_DURATION / 2,
            swung: None,
            moved: false,
            appearance: None,
        }
    }

    /// `ServerPlayer.updateOptions`.
    pub(super) fn options(&mut self, client: &ClientInformation) {
        let custom = EntityValue::Byte(client.model_customisation as i8);
        self.data.set(CUSTOMISATION, custom);
        let hand: MainHand = client.main_hand;
        self.data.set(MAIN_HAND, EntityValue::HumanoidArm(hand));
    }

    /// `handlePlayerCommand`. With no bed or mount, the rest has no effect; gliding starts in [`super::gliding`].
    pub(super) fn command(&mut self, command: PlayerCommandAction) {
        match command {
            PlayerCommandAction::StartSprinting | PlayerCommandAction::StopSprinting => {
                let sprinting = command == PlayerCommandAction::StartSprinting;
                self.data.set_flag(SPRINT, sprinting);
                self.attributes.set_sprinting(sprinting);
            }
            _ => {}
        }
    }

    /// A swing is only refused during the first half of the previous one, past its tick.
    pub(super) fn punch(&mut self, hand: Hand) {
        self.swing_as(hand, SwingKind::Whack, SWING_DURATION);
    }

    /// The same with the animation of an item. Whether the swing was accepted.
    pub(super) fn swing_as(&mut self, hand: Hand, kind: SwingKind, duration: u32) -> bool {
        let accepted = self.since_swing == 0 || self.since_swing > self.swing_hold;
        if accepted {
            self.since_swing = 0;
            self.swing_length = duration;
            self.swung = Some(Swing {
                hand,
                kind,
                duration,
            });
        }
        accepted
    }

    /// `LivingEntity.jumpFromGround`: a jump's velocity is added to what remains of previous ones.
    /// `factor`: `getBlockJumpFactor`; `boost`: that of the effect.
    pub(super) fn jump(&mut self, yaw: f32, factor: f32, boost: f32) {
        let power = JUMP_POWER * factor + boost;
        if power <= 1.0e-5 {
            return;
        }
        self.velocity[1] = self.velocity[1].max(f64::from(power));
        if self.data.flag(SPRINT) {
            let angle = yaw * (std::f64::consts::PI / 180.0) as f32;
            self.velocity[0] += f64::from(-sin(angle)) * 0.2;
            self.velocity[2] += f64::from(cos(angle)) * 0.2;
        }
        self.pushed = true;
    }
}

/// Should `viewer` see `target`? `range`: the tracking range, in blocks.
fn visible(viewer: &Playing, target: &Playing, range: i32, server_view: i32) -> bool {
    let spectator = |p: &Playing| p.player.game_mode == GameType::Spectator;
    if target.death.buried || spectator(target) && !spectator(viewer) {
        return false;
    }
    if !viewer.chunks.is_tracked(target.chunk_pos()) {
        return false;
    }
    within_reach(viewer, target.player.position, range, server_view)
}

/// `position` is within `range` blocks horizontally, and within the view distance of `viewer`.
pub(super) fn within_reach(
    viewer: &Playing,
    position: [f64; 3],
    range: i32,
    server_view: i32,
) -> bool {
    let view = player_view_distance(viewer.client.view_distance.into(), server_view);
    let reach = f64::from(range.min(view * 16));
    let apart = |axis: usize| viewer.player.position[axis] - position[axis];
    apart(0) * apart(0) + apart(2) * apart(2) <= reach * reach
}

pub(super) fn removal(id: i32) -> Option<Out> {
    encoded(&Clientbound::RemoveEntities(RemoveEntities {
        entity_ids: List(vec![VarInt(id)]),
    }))
    .ok()
}

impl Playing {
    /// End of the player's tick: what changes on them after the announcement and will only go out
    /// with the next one.
    pub(super) fn settle_appearance(&mut self) {
        let body = &mut self.body;
        body.head_yaw = self.player.yaw;
        body.attributes.create_speed();
        body.since_swing = body.since_swing.saturating_add(1);
        self.show_effects();
    }
}

impl Game {
    /// The tracking range, scaled by `entity-broadcast-range-percentage`.
    fn tracking_range(&self) -> i32 {
        let percentage = self.rules.entity_broadcast_range_percentage;
        percentage.saturating_mul(TRACKING_RANGE) / 100
    }

    /// Beyond that, nobody sees: the range, and the largest view distance.
    fn radius(&self) -> f64 {
        let view = player_view_distance(i32::MAX, self.rules.view_distance);
        f64::from(self.tracking_range().min(view * 16))
    }

    /// Sends `viewer` the appearance or disappearance of `target` if what they see changes.
    fn update_pair(&mut self, viewer: i32, target: i32) {
        let (range, server_view) = (self.tracking_range(), self.rules.view_distance);
        let (Some(from), Some(to)) = (self.players.get(&viewer), self.players.get(&target)) else {
            return;
        };
        let now = visible(from, to, range, server_view);
        if !self.tracker.set(viewer, target, now) {
            return;
        }
        let packets: Vec<_> = if now {
            // With the vehicle they sit in, which must be told again of who is new.
            let seated = self.passengers_of_the_vehicle(target);
            self.appearance(target).into_iter().chain(seated).collect()
        } else {
            removal(target).into_iter().collect()
        };
        if let Some(from) = self.players.get_mut(&viewer) {
            from.out.extend(packets);
        }
    }

    /// The spawn packets of `id`, encoded once for all newcomers until their next announcement.
    fn appearance(&mut self, id: i32) -> Vec<Out> {
        let kind = EntityType::from_name("minecraft:player");
        let (Some(playing), Some(kind)) = (self.players.get_mut(&id), kind) else {
            return Vec::new();
        };
        let body = &mut playing.body;
        body.appearance
            .get_or_insert_with(|| {
                let mut packets =
                    body.mirror
                        .appearance(kind, playing.uuid, &body.data, &body.attributes);
                // After the attributes, before the end of the batch.
                if let Some(equipment) = body.equipment.appearance(id) {
                    packets.insert(packets.len() - 1, equipment);
                }
                packets.iter().filter_map(|p| encoded(p).ok()).collect()
            })
            .clone()
    }

    /// `id` moved: who sees them and whom they see, among their neighbors.
    pub(super) fn reconsider(&mut self, id: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        self.tracker.move_to(id, playing.player.position);
        for (viewer, target) in self.changed_pairs(id) {
            self.update_pair(viewer, target);
        }
    }

    /// Those around `id` in the tracker's cells, sorted; `None` when they are so many that
    /// walking all the players costs less.
    fn neighbours(&self, id: i32) -> Option<Vec<i32>> {
        let most = self.players.len().saturating_sub(1) / NEAR_SHARE;
        self.tracker.candidates(id, self.radius(), most)
    }

    /// The (viewer, target) pairs with `id` whose visibility is no longer what tracking holds:
    /// almost none, hence the read-only pass first. What [`visible`] reads does not change when
    /// applying the previous ones.
    fn changed_pairs(&self, id: i32) -> Vec<(i32, i32)> {
        let Some(me) = self.players.get(&id) else {
            return Vec::new();
        };
        let (range, server_view) = (self.tracking_range(), self.rules.view_distance);
        let at = me.player.position;
        // In id order, as are the players to look at: one pass is enough.
        let mut viewers = self.tracker.seen_by(id).peekable();
        let mut targets = self.tracker.sees(id).peekable();
        let mut changed = Vec::new();
        let mut look_at = |other: i32, them: &Playing, far: bool| {
            let seen = viewers.next_if_eq(&other).is_some();
            let sees = targets.next_if_eq(&other).is_some();
            // Too far for either to see the other, and neither does: nothing changes.
            if far && !seen && !sees {
                return;
            }
            if visible(them, me, range, server_view) != seen {
                changed.push((other, id));
            }
            if visible(me, them, range, server_view) != sees {
                changed.push((id, other));
            }
        };
        if let Some(near) = self.neighbours(id) {
            for other in near {
                if let Some(them) = self.players.get(&other) {
                    look_at(other, them, false);
                }
            }
        } else {
            let radius = self.radius();
            for (&other, them) in self.players.iter().filter(|&(&other, _)| other != id) {
                let apart = |axis: usize| at[axis] - them.player.position[axis];
                let far = apart(0) * apart(0) + apart(2) * apart(2) > radius * radius;
                look_at(other, them, far);
            }
        }
        changed
    }

    /// Those present see the newcomer; the newcomer waits for their chunks.
    pub(super) fn show_newcomer(&mut self, id: i32) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        self.tracker.insert(id, playing.player.position);
        self.reconsider(id);
    }

    /// Those who saw `id` forget them.
    pub(super) fn hide(&mut self, id: i32) {
        let Some(removal) = removal(id) else {
            return;
        };
        for viewer in self.tracker.remove(id) {
            if let Some(viewer) = self.players.get_mut(&viewer) {
                viewer.out.push(removal.clone());
            }
        }
    }

    /// What each player has to announce this tick, to those who see them.
    pub(super) fn announce_all(&mut self) {
        let mut updates = Vec::new();
        let ids: Vec<i32> = self.players.keys().copied().collect();
        for id in ids {
            let Some(playing) = self.players.get_mut(&id) else {
                continue;
            };
            let body = &mut playing.body;
            let pushed = std::mem::take(&mut body.pushed);
            let now = state(&playing.player, body.head_yaw, body.velocity, pushed);
            body.mirror
                .announce(&now, &mut body.data, &mut body.attributes, &mut updates);
            // After the data, as in vanilla: the player's own slot (`ServerPlayer.tick`), then the
            // hands to the others (`doTick`), which follow `sendChanges`.
            let selected = playing.player.selected_slot;
            let player = &playing.player;
            if let Some(inventory) = player.changed_inventory() {
                body.equipment.update(inventory);
            }
            body.equipment
                .sync_menu(|| player.inventory(), &mut playing.out);
            // `detectEquipmentUpdates`: the attributes are sent with the next tick's data.
            if body.equipment.take_equipped(selected) {
                playing.refresh_equipment();
            }
            playing.send_bench_data();
            playing.unlock_by_items();
            // `advancements.flushDirty`, at the end of `ServerPlayer.tick`.
            playing.send_advancements(&self.advancement_tree);
            let body = &mut playing.body;
            let changes = body.equipment.change(id, selected);
            for packet in changes.into_iter().flatten() {
                updates.push(Update {
                    to_self: false,
                    packet,
                });
            }
            body.appearance = None;
            if std::mem::take(&mut body.hurt_marked) {
                updates.push(Update {
                    to_self: true,
                    packet: Clientbound::SetEntityMotion(SetEntityMotion {
                        entity_id: VarInt(id),
                        movement: lp(body.velocity),
                    }),
                });
            }
            self.deliver(id, &updates);
            updates.clear();
        }
    }

    /// The announcements of `id` to those who see them, and to the player itself those that concern
    /// it. Each recipient is looked up only once.
    pub(super) fn deliver(&mut self, id: i32, updates: &[Update]) {
        // Most ticks announce nothing.
        if updates.is_empty() {
            return;
        }
        let mut viewers = self.tracker.seen_by(id).peekable();
        let watched = viewers.peek().is_some();
        let encode = |update: &Update| {
            let out = (watched || update.to_self).then(|| encoded(&update.packet).ok())??;
            Some((update.to_self, out))
        };
        let outs: Vec<(bool, Out)> = updates.iter().filter_map(encode).collect();
        if outs.is_empty() {
            return;
        }
        for viewer in viewers {
            if let Some(viewer) = self.players.get_mut(&viewer) {
                viewer.out.extend(outs.iter().map(|(_, out)| out.clone()));
            }
        }
        if let Some(playing) = self.players.get_mut(&id) {
            let mine = outs.into_iter().filter(|(to_self, _)| *to_self);
            playing.out.extend(mine.map(|(_, out)| out));
        }
    }

    /// `sendToTrackingPlayersAndSelf`.
    pub(super) fn show_to_viewers_and_self(&mut self, id: i32, packet: Clientbound<'static>) {
        let update = Update {
            to_self: true,
            packet,
        };
        self.deliver(id, &[update]);
    }

    /// The swing of a use which took (`swingAndResetAttackStrength`): the client has its own.
    pub(super) fn swing_arm(&mut self, id: i32, offhand: bool) {
        let hand = if offhand { Hand::Off } else { Hand::Main };
        if let Some(playing) = self.players.get_mut(&id) {
            playing.body.punch(hand);
            // `swingAndResetAttackStrength`: only a swing which took.
            if playing.body.swung.is_some() {
                playing.charge.reset();
            }
        }
        self.swing_accepted(id);
    }

    /// The same for a use which the client leaves to the server (`SUCCESS_SERVER`): the player
    /// is told too.
    pub(super) fn swing_arm_of_all(&mut self, id: i32, offhand: bool) {
        let hand = if offhand { Hand::Off } else { Hand::Main };
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.body.punch(hand);
        if let Some(swing) = playing.body.swung.take() {
            playing.charge.reset();
            self.swing(id, swing, true);
        }
    }

    /// Shows the swing accepted since the last call, if any.
    pub(super) fn swing_accepted(&mut self, id: i32) {
        let playing = self.players.get_mut(&id);
        if let Some(swing) = playing.and_then(|playing| playing.body.swung.take()) {
            self.swing(id, swing, false);
        }
    }

    /// The arm swing.
    fn swing(&mut self, id: i32, shown: Swing, to_self: bool) {
        let swing = Clientbound::SwingAnimation(SwingAnimation {
            entity_id: VarInt(id),
            hand: shown.hand,
            kind: shown.kind,
            duration: VarInt(i32::try_from(shown.duration).unwrap_or(i32::MAX)),
        });
        let update = Update {
            to_self,
            packet: swing,
        };
        self.deliver(id, &[update]);
    }
}

#[cfg(test)]
pub(super) mod tests;
