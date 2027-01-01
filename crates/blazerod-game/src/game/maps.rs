//! Maps in play: the empty map which becomes a filled one (`EmptyMapItem`), and each tick who
//! holds each map, their markers, what they draw and what they are sent
//! (`MapItemSavedData.tickCarriedBy`, `ServerPlayer.synchronizeSpecialItemUpdates`).

use std::collections::{BTreeMap, BTreeSet, HashMap, btree_map::Entry};

use blazerod_data::{Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{MapIcon, MapItemData, MapPatch};
use blazerod_protocol::{List, VarInt};

use super::eating::PLAYERS_SOURCE;
use super::treasure::is_map;
use super::{Game, LEVELS, Out, Playing, encoded};
use crate::block::Direction;
use crate::hanging::Frame;
use crate::inventory::{Bench, MapFacts, OFFHAND, PENDING, Post, SLOTS, Slot, Stack, item_tagged};
use crate::map::draw::{Changed, Level, draw};
use crate::map::{MapData, PIXELS, SIDE, map_decoration, next_id};

/// `map_decoration_type` of a player on the map, beyond its edge and far beyond.
const PLAYER: i32 = 0;
const FRAME: i32 = 1;
/// No frame takes a map with more counted marks than this (`isTrackedCountOverLimit`).
const TRACKED: usize = 256;
const PLAYER_OFF_MAP: i32 = 6;
const PLAYER_OFF_LIMITS: i32 = 7;
/// Beyond this many pixels from the middle a player is past the edge.
const EDGE: f32 = 63.0;
/// And beyond this many, far.
const FAR: f32 = 320.0;
/// The slots of what is worn: what hides a marker is looked for there.
const WORN: std::ops::Range<usize> = 36..OFFHAND;
/// No map takes more marks from stacks, whatever names they give them.
const MARKS: usize = 64;
/// Icons which changed are sent at the first of this many changes.
const ICON_PERIOD: u32 = 5;

#[derive(Debug, Default)]
pub(super) struct Maps {
    known: BTreeMap<i32, Known>,
    /// What the counter file holds.
    counter: Option<Tag>,
    counter_changed: bool,
    /// The maps to be read from their files.
    wanted: Vec<i32>,
}

#[derive(Debug)]
enum Known {
    Reading,
    /// No file, or one which cannot be read: nothing is drawn on it nor written over it.
    Missing,
    Here(Box<Open>),
}

#[derive(Debug)]
struct Open {
    data: MapData,
    /// Those who have the map on them, by entity id.
    holders: BTreeMap<i32, Holder>,
    /// Not written since it changed.
    changed: bool,
    /// The marks which the stacks of the holders put on the map, by name. No file has them.
    marks: BTreeMap<String, Icon>,
    /// The turn of the marks when a frame last showed a map of the Nether.
    spun: u8,
}

#[derive(Debug, Default)]
struct Holder {
    step: u32,
    /// What this client has not been sent of the colours.
    colors: Option<Changed>,
    icon: Option<Icon>,
    /// Wears what hides their marker from the others.
    hidden: bool,
    /// Was sent it for a frame: they are kept though they do not carry it.
    framed: bool,
    icons_changed: bool,
    /// Counts the ticks on which the icons had changed.
    waited: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Icon {
    kind: i32,
    at: [i8; 2],
    turn: u8,
}

/// What a player has on them of one map.
#[derive(Debug, Clone, Copy, Default)]
struct Carried {
    stacks: u8,
    hands: u8,
}

impl Holder {
    fn new() -> Self {
        let last = (SIDE - 1) as u8;
        Self {
            colors: Some(Changed {
                min: [0, 0],
                max: [last, last],
            }),
            icons_changed: true,
            ..Self::default()
        }
    }
}

/// Where the marker of a player at `x`, `z` looking to `yaw` stands on `map`
/// (`calculateDecorationLocationAndType`); `None` if it is not shown.
fn icon(map: &MapData, [x, z]: [f64; 2], yaw: f32, time: i64) -> Option<Icon> {
    let blocks = f32::from(1_u8 << map.scale);
    let [dx, dz] = [(x, map.center[0]), (z, map.center[1])]
        .map(|(at, center)| (at - f64::from(center)) as f32 / blocks);
    let kind = if [dx, dz].iter().all(|d| (-EDGE..=EDGE).contains(d)) {
        PLAYER
    } else if dx.abs() < FAR && dz.abs() < FAR {
        PLAYER_OFF_MAP
    } else if map.unlimited_tracking {
        PLAYER_OFF_LIMITS
    } else {
        return None;
    };
    // In half pixels, held at the edges.
    let at = [dx, dz].map(|d| match d {
        d if d <= -EDGE => i8::MIN,
        d if d >= EDGE => i8::MAX,
        d => (f64::from(d * 2.0) + 0.5) as i32 as i8,
    });
    let yaw = f64::from(yaw);
    let rounded = yaw + if yaw < 0.0 { -8.0 } else { 8.0 };
    let turn = match map.dimension == "minecraft:the_nether" {
        true => spin(time),
        false => (rounded * 16.0 / 360.0) as i32 as u8 & 15,
    };
    Some(Icon { kind, at, turn })
}

/// `calculateRotation` in the Nether: no mark points anywhere, each turns with the time.
fn spin(time: i64) -> u8 {
    let s = (time / 10) as i32;
    let mixed = s
        .wrapping_mul(s)
        .wrapping_mul(34_187_121)
        .wrapping_add(s.wrapping_mul(121));
    (mixed >> 15 & 15) as u8
}

/// Where the mark of a frame at `cell`, turned `turn` degrees, stands: on the map, or beyond
/// its edges on one which shows all.
fn frame_icon(map: &MapData, [x, z]: [i32; 2], turn: i32, time: i64) -> Option<Icon> {
    let stands = icon(map, [f64::from(x), f64::from(z)], turn as f32, time)?;
    let shown = stands.kind == PLAYER || map.unlimited_tracking;
    shown.then_some(Icon {
        kind: FRAME,
        ..stands
    })
}

/// Where one `mark` of a `map_decorations` stands: within the edges, or beyond them on a map
/// which shows all.
fn stack_mark(map: &MapData, mark: &Tag, time: i64) -> Option<Icon> {
    let Tag::Compound(mark) = mark else {
        return None;
    };
    let kind = mark.get("type").and_then(crate::player::identifier)?;
    let kind = map_decoration(kind.as_str())?;
    let [x, z] = ["x", "z"].map(|key| mark.get(key).and_then(Tag::as_double));
    let yaw = mark.get("rotation").and_then(Tag::as_float)?;
    let stands = icon(map, [x?, z?], yaw, time)?;
    (stands.kind == PLAYER || map.unlimited_tracking).then_some(Icon { kind, ..stands })
}

impl Open {
    fn mark_colors(&mut self, changed: Changed) {
        self.changed = true;
        for holder in self.holders.values_mut() {
            Changed::add(&mut holder.colors, changed.min);
            Changed::add(&mut holder.colors, changed.max);
        }
    }

    /// The marks which `marks`, the `map_decorations` of a stack, adds to the map
    /// (`MapItemSavedData.addDecoration`).
    fn add_marks(&mut self, marks: &Tag, time: i64) {
        let Tag::Compound(marks) = marks else {
            return;
        };
        for (name, mark) in marks.iter() {
            let name = name.to_string_lossy();
            if self.marks.len() >= MARKS || self.marks.contains_key(&*name) {
                continue;
            }
            let Some(icon) = stack_mark(&self.data, mark, time) else {
                continue;
            };
            self.marks.insert(name.to_owned(), icon);
            self.mark_icons();
        }
    }

    /// Those who carry the map stay its holders, and those who see it in a frame, whose own
    /// marker goes.
    fn keep_holders(
        &mut self,
        carriers: &BTreeMap<i32, Carried>,
        players: &BTreeMap<i32, Playing>,
        elsewhere: impl Fn(&i32) -> bool,
    ) {
        let before = self.holders.len();
        let mut gone = false;
        self.holders.retain(|player, holder| {
            // Whoever is in another dimension has their turn with it, and is left as they are.
            if elsewhere(player) {
                return true;
            }
            let carries = carriers.contains_key(player);
            if !carries {
                gone |= holder.icon.take().is_some();
            }
            carries || holder.framed && players.contains_key(player)
        });
        if gone || self.holders.len() != before {
            self.mark_icons();
        }
    }

    fn mark_icons(&mut self) {
        for holder in self.holders.values_mut() {
            holder.icons_changed = true;
        }
    }

    /// The packet due to the holder `player`, if any (`HoldingPlayer.nextUpdatePacket`).
    fn update(&mut self, id: i32, player: i32, time: i64) -> Option<Out> {
        let holder = self.holders.get_mut(&player)?;
        let colors = holder.colors.take();
        let due = holder.icons_changed && {
            let waited = holder.waited;
            holder.waited = waited.wrapping_add(1);
            waited % ICON_PERIOD == 0
        };
        if colors.is_none() && !due {
            return None;
        }
        holder.icons_changed &= !due;
        let icons = due.then(|| {
            // What one wears hides them from the others, not from themself.
            let shown = |(&other, holder): (&i32, &Holder)| {
                holder.icon.filter(|_| other == player || !holder.hidden)
            };
            let icons = self.holders.iter().filter_map(shown);
            let frames = self.data.frames();
            let frames = frames.filter_map(|(cell, turn)| frame_icon(&self.data, cell, turn, time));
            List(
                self.marks
                    .values()
                    .copied()
                    .chain(frames)
                    .chain(icons)
                    .map(|icon| MapIcon {
                        kind: VarInt(icon.kind),
                        x: icon.at[0].cast_unsigned(),
                        y: icon.at[1].cast_unsigned(),
                        turn: icon.turn,
                        name: None,
                    })
                    .collect(),
            )
        });
        let patch = colors.map(|Changed { min, max }| {
            let [left, top] = min.map(usize::from);
            let [right, bottom] = max.map(usize::from);
            let rows = (top..=bottom).map(|row| &self.data.colors[row * SIDE..][left..=right]);
            MapPatch {
                width: (right - left + 1) as u8,
                height: (bottom - top + 1) as u8,
                x: min[0],
                y: min[1],
                colors: rows.flatten().copied().collect(),
            }
        });
        encoded(&Clientbound::MapItemData(MapItemData {
            map: VarInt(id),
            scale: self.data.scale,
            locked: self.data.locked,
            icons,
            patch,
        }))
        .ok()
    }
}

impl Maps {
    /// The map `id`; asks for its file at the first mention. An id which was never given out
    /// is not looked for, so a client cannot make the list grow.
    fn open(&mut self, id: i32) -> Option<&mut Open> {
        let last = match &self.counter {
            Some(Tag::Compound(counter)) => counter.get("map").and_then(Tag::as_int),
            _ => None,
        };
        let given = last.is_some_and(|last| (0..=last).contains(&id));
        if let Entry::Vacant(entry) = self.known.entry(id)
            && given
        {
            entry.insert(Known::Reading);
            self.wanted.push(id);
        }
        match self.known.get_mut(&id) {
            Some(Known::Here(open)) => Some(open),
            _ => None,
        }
    }

    /// The id of the next new map.
    fn next(&self) -> i32 {
        next_id(self.counter.as_ref()).0
    }

    /// Gives out the next id.
    fn give_out(&mut self) -> i32 {
        let (id, counter) = next_id(self.counter.as_ref());
        (self.counter, self.counter_changed) = (Some(counter), true);
        id
    }

    fn keep(&mut self, id: i32, data: MapData) {
        let open = Open {
            data,
            holders: BTreeMap::new(),
            changed: true,
            marks: BTreeMap::new(),
            spun: 0,
        };
        self.known.insert(id, Known::Here(Box::new(open)));
    }

    /// The maps taken from a cartography table, each drawn up from another, in the order of
    /// their ids (`MapItemSavedData.scaled` and `locked`).
    pub(super) fn draw_up(&mut self, made: &[(i32, Post)]) {
        for &(source, post) in made {
            let id = self.give_out();
            let Some(Known::Here(open)) = self.known.get(&source) else {
                continue;
            };
            let data = match post {
                Post::Scale => open.data.scaled(),
                Post::Lock => open.data.locked(),
            };
            self.keep(id, data);
        }
    }

    /// What is known of the maps which `stacks` show; the others are asked for.
    pub(super) fn facts<'a>(&mut self, stacks: impl Iterator<Item = &'a Stack>) -> Vec<MapFacts> {
        let ids: BTreeSet<i32> = stacks.filter_map(|stack| stack.kind.map).collect();
        let facts = ids.into_iter().filter_map(|id| {
            let data = &self.open(id)?.data;
            Some(MapFacts {
                id,
                scale: data.scale,
                locked: data.locked,
            })
        });
        facts.collect()
    }

    #[cfg(test)]
    pub(super) fn data(&self, id: i32) -> Option<&MapData> {
        match self.known.get(&id)? {
            Known::Here(open) => Some(&open.data),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(super) fn mark(&mut self, id: i32, cell: [i32; 3]) -> bool {
        self.open(id)
            .is_some_and(|open| open.data.mark_frame(cell, 0, 0))
    }

    /// A new map around `at` which shows `colors` from the start and marks what is beyond its
    /// edges too (`ExplorationMapFunction`), and its id.
    pub(super) fn chart(
        &mut self,
        dimension: &str,
        at: [i32; 2],
        scale: u8,
        colors: Box<[u8; PIXELS]>,
    ) -> i32 {
        let id = self.give_out();
        let mut data = MapData::new(dimension, at.map(f64::from), scale);
        data.unlimited_tracking = true;
        data.colors = colors;
        self.keep(id, data);
        id
    }

    /// A new blank map of `dimension` around `at`, and its id.
    pub(super) fn create(&mut self, dimension: &str, at: [f64; 2]) -> i32 {
        let id = self.give_out();
        self.keep(id, MapData::new(dimension, at, 0));
        id
    }
}

impl Playing {
    /// The maps among what the player has on them.
    fn maps_carried(&mut self, marks: &mut Vec<(i32, Tag)>) -> HashMap<i32, Carried> {
        let selected = usize::from(self.player.selected_slot);
        let mut carried: HashMap<i32, Carried> = HashMap::new();
        // `Inventory.contains`: what is carried and worn, not the grid nor the open container.
        let slots = self.player.inventory_mut().slots.iter().take(SLOTS);
        for (slot, stack) in slots.enumerate() {
            let Slot::Stack(stack) = stack else {
                continue;
            };
            if let Some(map) = stack.kind.map
                && is_map(stack.kind.item)
            {
                if let Some(mark) = stack.component("map_decorations") {
                    marks.push((map, mark.clone()));
                }
                let entry = carried.entry(map).or_default();
                entry.stacks = entry.stacks.saturating_add(1);
                entry.hands += u8::from(slot == selected) + u8::from(slot == OFFHAND);
            }
        }
        carried
    }

    fn hides_its_marker(&mut self) -> bool {
        self.player.inventory_mut().slots[WORN].iter().any(|slot| {
            matches!(slot, Slot::Stack(stack)
                if item_tagged(stack.kind.item, "minecraft:map_invisibility_equipment"))
        })
    }
}

impl Game {
    /// What `maps/last_id.dat` holds, at the start.
    pub fn load_map_counter(&mut self, data: &Tag) -> bool {
        let read = matches!(data, Tag::Compound(_));
        if read {
            self.maps.counter = Some(data.clone());
        }
        read
    }

    /// The maps whose files are to be read, then given to [`Game::map_read`].
    pub fn take_map_requests(&mut self) -> Vec<i32> {
        std::mem::take(&mut self.maps.wanted)
    }

    /// What the file of the map `id` holds, `None` if there is none or it cannot be read.
    pub fn map_read(&mut self, id: i32, data: Option<&Tag>) {
        let Some(known) = self.maps.known.get_mut(&id) else {
            return;
        };
        if !matches!(known, Known::Reading) {
            return;
        }
        *known = match data.and_then(MapData::read) {
            Some(data) => Known::Here(Box::new(Open {
                data,
                holders: BTreeMap::new(),
                changed: false,
                marks: BTreeMap::new(),
                spun: 0,
            })),
            None => Known::Missing,
        };
    }

    /// The saved data of the maps which changed since it was last taken, each with the id of
    /// its map; `None` is the counter's ([`crate::map::COUNTER`]).
    pub fn take_maps(&mut self) -> Vec<(Option<i32>, Tag)> {
        let mut changed = Vec::new();
        if std::mem::take(&mut self.maps.counter_changed)
            && let Some(counter) = &self.maps.counter
        {
            changed.push((None, counter.clone()));
        }
        for (&id, known) in &mut self.maps.known {
            if let Known::Here(open) = known
                && std::mem::take(&mut open.changed)
            {
                changed.push((Some(id), open.data.write()));
            }
        }
        changed
    }

    /// Before a click of `id` at a cartography table, a crafting table or a crafter: the window
    /// learns of the maps the player has on them, on the cursor or in it, and of the id of the
    /// next one.
    pub(super) fn seat_maps(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let inventory = playing.player.inventory_mut();
        let reads = matches!(inventory.bench, Some(Bench::Cartography | Bench::Table));
        if !reads && inventory.crafter.is_none() {
            return;
        }
        let slots = inventory.slots.iter().filter_map(|slot| match slot {
            Slot::Stack(stack) => Some(stack),
            _ => None,
        });
        inventory.charts.maps = self.maps.facts(slots.chain(&inventory.cursor));
        inventory.charts.free = self.maps.next();
    }

    /// What a crafter gives out, a map to be drawn up with its own id (`onCraftedBySystem`).
    pub(super) fn draw_crafted_map(&mut self, stack: Stack) -> Stack {
        let pending = stack.component(PENDING) == Some(&Tag::Int(Post::Scale as i32));
        let Some(source) = stack.kind.map.filter(|_| pending) else {
            return stack;
        };
        let id = self.maps.next();
        self.maps.draw_up(&[(source, Post::Scale)]);
        let stack = stack.with_component(PENDING, None);
        stack.with_component("map_id", Some(Tag::Int(id)))
    }

    /// The empty map `id` has just used (`EmptyMapItem.use`).
    pub(super) fn use_empty_map(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(offhand) = playing.unfolds.take() else {
            return;
        };
        let slot = playing.hand_slot(offhand);
        let at = playing.player.position;
        let map = self.maps.create(LEVELS[self.dimension], [at[0], at[2]]);
        let filled =
            Stack::plain(Item::FILLED_MAP, 1).with_component("map_id", Some(Tag::Int(map)));
        if let Some(changed) = self.filled(id, slot, filled, false)
            && let Some(playing) = self.players.get_mut(&id)
        {
            playing.send_slots(&changed);
        }
        let sound = SoundEvent::UI_CARTOGRAPHY_TABLE_TAKE_RESULT.id();
        self.play_entity_sound(None, id, at, i32::from(sound), PLAYERS_SOURCE, 1.0, 1.0);
    }

    /// The map of the frame `id` is shown to every player, its frame marked on it
    /// (`ServerEntity.sendChanges`, `tickCarriedBy` of a framed map).
    pub(super) fn show_framed_map(&mut self, id: i32) {
        let Some(frame) = self.entities.store.get::<Frame>(id) else {
            return;
        };
        let Some(map) = frame.map() else {
            return;
        };
        let (cell, facing) = (frame.block, frame.facing);
        let marks = frame.item.as_ref();
        let marks = marks.and_then(|item| item.component("map_decorations").cloned());
        let Some(open) = self.maps.open(map) else {
            return;
        };
        // `get2DDataValue`, in degrees: a frame on a floor or a ceiling counts as -1.
        let turn = match facing {
            Direction::South => 0,
            Direction::West => 90,
            Direction::North => 180,
            Direction::East => 270,
            Direction::Down | Direction::Up => -90,
        };
        if open.data.tracking_position && open.data.mark_frame(cell, turn, id) {
            open.changed = true;
            open.mark_icons();
        }
        // `addDecoration` reads the time at each showing: in the Nether the mark has turned.
        if open.data.dimension == "minecraft:the_nether" && open.spun != spin(self.time) {
            open.spun = spin(self.time);
            open.mark_icons();
        }
        if let Some(marks) = marks {
            open.add_marks(&marks, self.time);
        }
        let mut players: Vec<i32> = self.players.keys().copied().collect();
        players.sort_unstable();
        for player in players {
            open.holders
                .entry(player)
                .or_insert_with(Holder::new)
                .framed = true;
            if let Some(out) = open.update(map, player, self.time)
                && let Some(playing) = self.players.get_mut(&player)
            {
                playing.out.push(out);
            }
        }
    }

    /// Whether the map `map` counts too many marks to go into a frame: its banners, frames and
    /// players.
    pub(super) fn crowded_map(&mut self, map: i32) -> bool {
        self.maps.open(map).is_some_and(|open| {
            let players = open.holders.values().filter(|h| h.icon.is_some());
            open.data.marked() + players.count() > TRACKED
        })
    }

    /// `removedFromFrame`: the frame of `cell` no longer marks the map.
    pub(super) fn unframe_map(&mut self, map: i32, cell: [i32; 3]) {
        if let Some(open) = self.maps.open(map)
            && open.data.unmark_frame(cell)
        {
            open.changed = true;
            open.mark_icons();
        }
    }

    /// One tick of every map somebody has on them: who holds it, the markers, what is drawn and
    /// what is sent. A tick reads each inventory once, whatever the number of holders.
    pub(super) fn tick_maps(&mut self) {
        // By map, the players who carry it.
        let mut carried: BTreeMap<i32, BTreeMap<i32, Carried>> = BTreeMap::new();
        let mut marks = Vec::new();
        for (&player, playing) in &mut self.players {
            // The body of a dead player is removed (`tickDeath`), and they with it.
            if playing.death.buried {
                continue;
            }
            for (map, has) in playing.maps_carried(&mut marks) {
                carried.entry(map).or_default().insert(player, has);
            }
        }
        // The maps are the server's: who is in another dimension has their turn with it, and
        // is left as they are.
        let others = &self.others;
        let elsewhere = |player: &i32| {
            others
                .iter()
                .any(|level| level.players.contains_key(player))
        };
        for (&id, known) in &mut self.maps.known {
            if let Known::Here(open) = known
                && !carried.contains_key(&id)
            {
                open.keep_holders(&BTreeMap::new(), &self.players, elsewhere);
            }
        }
        for (id, carriers) in carried {
            let Some(open) = self.maps.open(id) else {
                continue;
            };
            open.keep_holders(&carriers, &self.players, elsewhere);
            for (_, mark) in marks.iter().filter(|(map, _)| *map == id) {
                open.add_marks(mark, self.time);
            }
            let here = open.data.dimension == LEVELS[self.dimension];
            let mut moved = false;
            for &player in carriers.keys() {
                let holder = open.holders.entry(player).or_insert_with(Holder::new);
                let Some(playing) = self.players.get_mut(&player) else {
                    continue;
                };
                let shown = here && open.data.tracking_position;
                let [x, _, z] = playing.player.position;
                let now = shown
                    .then(|| icon(&open.data, [x, z], playing.player.yaw, self.time))
                    .flatten();
                let hidden = playing.hides_its_marker();
                moved |= now != holder.icon || hidden != holder.hidden;
                (holder.icon, holder.hidden) = (now, hidden);
            }
            // Vanilla takes a hidden marker away and puts it back at each tick, which counts
            // as a change while there is somebody to hide it from.
            let hiding = open.holders.len() > 1 && open.holders.values().any(|h| h.hidden);
            if moved || hiding {
                open.mark_icons();
            }
            for (&player, has) in &carriers {
                let Some(playing) = self.players.get(&player) else {
                    continue;
                };
                for _ in 0..has.hands {
                    if !here || open.data.locked {
                        break;
                    }
                    let Some(holder) = open.holders.get_mut(&player) else {
                        break;
                    };
                    holder.step = holder.step.wrapping_add(1);
                    let [x, _, z] = playing.player.position;
                    let level = Level {
                        chunk: |pos| {
                            let loaded = self.chunks.get(pos)?;
                            Some((&loaded.chunk, &loaded.surface))
                        },
                        ceiling: LEVELS[self.dimension] == "minecraft:the_nether",
                    };
                    let step = holder.step;
                    if let Some(changed) = draw(&mut open.data, &level, [x, z], step) {
                        open.mark_colors(changed);
                    }
                }
            }
            for (player, has) in carriers {
                for _ in 0..has.stacks {
                    let Some(out) = open.update(id, player, self.time) else {
                        continue;
                    };
                    if let Some(playing) = self.players.get_mut(&player) {
                        playing.out.push(out);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
