//! The window of a beacon (`BeaconMenu`): one slot for the payment and two powers to choose.

use blazerod_data::{MobEffect, SoundEvent};
use blazerod_protocol::BlockPos;
use blazerod_protocol::text::Text;
use blazerod_world::save::GameType;

use super::{Open, custom_name, locked};
use crate::game::Game;
use crate::game::beacons::{self, keep, power};
use crate::inventory::Slot;

/// The `minecraft:menu` registry.
const MENU: i32 = 10;

impl Game {
    /// `useWithoutItem` of a beacon.
    pub(in crate::game) fn open_beacon(&mut self, id: i32, pos: BlockPos) {
        let at = [pos.x, pos.y, pos.z];
        let entity = self.chunks.block_entity(at);
        let title = custom_name(entity).unwrap_or_else(|| Text::translatable("container.beacon"));
        let locked = locked(entity);
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        if locked && playing.player.game_mode != GameType::Spectator {
            self.refuse_locked(id, at.map(|c| f64::from(c) + 0.5), title);
            return;
        }
        self.open_menu(id, MENU, &title, Open::Beacon(pos), &mut [Slot::Empty]);
    }

    /// `handleSetBeaconPacket`, the powers as `minecraft:mob_effect` ids. A choice which the
    /// pyramid does not give, or with nothing paid, puts the player out.
    pub(in crate::game) fn set_beacon(
        &mut self,
        id: i32,
        primary: Option<i32>,
        second: Option<i32>,
    ) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        let Some(Open::Beacon(pos)) = playing.window.open else {
            return;
        };
        if !playing.window_valid(&self.chunks) {
            return;
        }
        let paid = matches!(
            playing.player.inventory().container_slots(),
            [Slot::Stack(_)]
        );
        let effect = |number: i32| MobEffect::from_id(u16::try_from(number).ok()?);
        let (primary, second) = (primary.map(effect), second.map(effect));
        let unknown = primary == Some(None) || second == Some(None);
        let (primary, second) = (primary.flatten(), second.flatten());
        let at = [pos.x, pos.y, pos.z];
        let beacon = self.beacon(at);
        if unknown || !paid || !beacons::valid(primary, second, beacon.levels) {
            self.expelled.push((id, "multiplayer.disconnect.generic"));
            return;
        }
        if beacon.beam() {
            self.beacon_sound(at, SoundEvent::BLOCK_BEACON_POWER_SELECT);
        }
        self.chunks.write_worker(at, false, |entry| {
            keep(entry, power(primary), power(second));
        });
        if let Some(playing) = self.players.get_mut(&id) {
            playing.player.inventory_mut().spend_payment();
            playing.body.equipment.touch();
        }
    }
}
