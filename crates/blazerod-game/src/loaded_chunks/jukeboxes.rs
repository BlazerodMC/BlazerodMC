//! The jukeboxes of the loaded chunks. The disc is `RecordItem` of the block entity, and a song
//! plays while the entry counts `ticks_since_song_started`.

use blazerod_data::synced::JUKEBOX_SONG;
use blazerod_data::{Block, properties};
use blazerod_nbt::{Compound, Tag, read_network};

use super::LoadedChunks;
use crate::collision::BlockView;
use crate::inventory::{Slot, Stack, read_slot};
use crate::world_change::UPDATE_CLIENTS;

/// The level events which start and stop the music.
const PLAY: i32 = 1010;
pub(crate) const STOP: i32 = 1011;
const PLAYED: &str = "ticks_since_song_started";
/// How long a song is still on after its length (`SONG_END_PADDING_TICKS`).
const PADDING: i64 = 20;

/// The entry of `jukebox_song` which `stack` plays: what its `jukebox_playable` says, else the
/// song of the music disc it is.
pub(crate) fn song_of(stack: &Stack) -> Option<u16> {
    let name = match stack.patch("jukebox_playable") {
        Some(Some(Tag::String(name))) => name.to_string_lossy(),
        Some(_) => return None,
        None => stack
            .kind
            .item
            .name()
            .strip_prefix("minecraft:music_disc_")?
            .to_owned(),
    };
    match name.contains(':') {
        true => JUKEBOX_SONG.registry.id(&name),
        false => JUKEBOX_SONG.registry.id(&format!("minecraft:{name}")),
    }
}

/// `loadAdditional`: the song of the disc of `entry` goes on from what `data` says, else from
/// where it was in `previous`, which holds the same disc. One which is over is not taken up.
pub(crate) fn keep_song(entry: &mut Compound, data: &Compound, previous: Option<&Compound>) {
    let Some((length, _)) = record(entry)
        .and_then(|stack| song_of(&stack))
        .and_then(song)
    else {
        return;
    };
    let said = data.get(PLAYED).and_then(crate::player::number);
    let said = said
        .map(|ticks| ticks as i64)
        .filter(|&ticks| ticks < length + PADDING);
    let kept = said
        .map(Tag::Long)
        .or_else(|| previous?.get(PLAYED).cloned());
    if let Some(ticks) = kept {
        entry.insert(PLAYED, ticks);
    }
}

/// The length in ticks and the comparator output of a song.
fn song(id: u16) -> Option<(i64, u8)> {
    let entry = JUKEBOX_SONG.values.get(usize::from(id))?;
    let Ok((Some(Tag::Compound(song)), _)) = read_network(entry.nbt, u64::MAX) else {
        return None;
    };
    let Some(&Tag::Float(seconds)) = song.get("length_in_seconds") else {
        return None;
    };
    let Some(&Tag::Int(output)) = song.get("comparator_output") else {
        return None;
    };
    Some(((seconds * 20.0).ceil() as i64, output.clamp(0, 15) as u8))
}

fn record(entry: &Compound) -> Option<Stack> {
    match read_slot(entry.get("RecordItem")?) {
        Slot::Stack(stack) => Some(stack),
        _ => None,
    }
}

impl LoadedChunks {
    /// The disc in the jukebox at `pos`.
    pub(crate) fn record(&self, pos: [i32; 3]) -> Option<Stack> {
        record(self.worker_entry(pos)?)
    }

    /// `JukeboxSongPlayer.stop`, for the disc which data took out of the jukebox at `pos`: the
    /// entry there is already the new one, `was` the one before.
    pub(crate) fn disc_replaced(&mut self, pos: [i32; 3], was: &Compound) {
        let now = self.worker_entry(pos);
        let replaced = now.is_some_and(|now| !crate::block_data::same_record(was, now));
        if was.get(PLAYED).is_some() && replaced {
            self.level_events.push((pos, STOP, 0));
            self.song_changed(pos);
        }
    }

    pub(crate) fn song_playing(&self, pos: [i32; 3]) -> bool {
        let entry = self.worker_entry(pos);
        entry.is_some_and(|entry| entry.get(PLAYED).is_some())
    }

    /// What a comparator reads of the disc, whether its song still plays or not.
    pub(crate) fn record_signal(&self, pos: [i32; 3]) -> u8 {
        let id = self.record(pos).and_then(|stack| song_of(&stack));
        id.and_then(song).map_or(0, |(_, output)| output)
    }

    /// `setTheItem`: the disc of the jukebox at `pos` is now `disc`, none if `None`.
    pub(crate) fn set_record(&mut self, pos @ [x, y, z]: [i32; 3], disc: Option<&Stack>) {
        let Some(state) = self.block_state(x, y, z) else {
            return;
        };
        if state.block() != Block::JUKEBOX {
            return;
        }
        let was_playing = self.song_playing(pos);
        let playing = disc.and_then(song_of);
        self.write_worker(pos, false, |entry| {
            super::take_out(entry, &["RecordItem", PLAYED]);
            if let Some(disc) = disc {
                entry.insert("RecordItem", Tag::Compound(Stack::entry(disc)));
            }
            if playing.is_some() {
                entry.insert(PLAYED, Tag::Long(0));
            }
        });
        self.hold_worker(pos);
        if let Some(new) = state.set(properties::HAS_RECORD, disc.is_some()) {
            self.change_block(pos, new, UPDATE_CLIENTS);
        }
        match playing {
            Some(song) => self.level_events.push((pos, PLAY, song.into())),
            None if was_playing => self.level_events.push((pos, STOP, 0)),
            None => {}
        }
        self.song_changed(pos);
    }

    fn song_changed(&mut self, pos: [i32; 3]) {
        self.update_neighbors(pos, Block::JUKEBOX);
        self.output_changed(pos, Block::JUKEBOX);
    }

    /// The tick of a jukebox: whether notes are to rise from it.
    pub(crate) fn jukebox_tick(&mut self, pos: [i32; 3]) -> bool {
        let Some(&Tag::Long(played)) = self.worker_entry(pos).and_then(|e| e.get(PLAYED)) else {
            return false;
        };
        let length = self.record(pos).and_then(|stack| song_of(&stack));
        let over = match length.and_then(song) {
            Some((length, _)) => played >= length + PADDING,
            None => true,
        };
        if over {
            self.write_worker(pos, false, |entry| super::take_out(entry, &[PLAYED]));
            self.level_events.push((pos, STOP, 0));
            self.song_changed(pos);
            return false;
        }
        self.write_worker(pos, false, |entry| {
            entry.insert(PLAYED, Tag::Long(played.saturating_add(1)));
        });
        played % 20 == 0
    }

    /// Takes the disc away to give it to who asked, if there is one.
    pub(crate) fn take_record(&mut self, pos: [i32; 3]) -> Option<Stack> {
        let disc = self.record(pos)?;
        self.set_record(pos, None);
        Some(disc)
    }
}
