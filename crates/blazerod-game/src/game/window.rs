//! The window a player has open over their inventory (`ServerPlayer.openMenu`,
//! `closeContainer`, `AbstractContainerMenu.stillValid`): that of a crafting table, a
//! stonecutter, a smithing table, a loom, a grindstone, a furnace, a barrel or a chest.

use blazerod_data::{Block, BlockState, StatType, properties};
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{ContainerClose, ContainerSetData, OpenScreen};
use blazerod_protocol::play::item::ItemStack;
use blazerod_protocol::{BlockPos, RawNbt, VarInt};
use blazerod_text::{Color, Text};
use blazerod_world::save::GameType;
use blazerod_worldgen::random::RandomSource;

use super::breaking::GUARDED;
use super::movement::View;
use super::place::BLOCKS_SOURCE;
use super::{Game, Playing, beacons, system_overlay};
use crate::block::{Direction, connected, copper, has_tag};
use crate::collision::{BlockView, Bounds};
use crate::container;
use crate::furnace::{FurnaceKind, RESULT};
use crate::inventory::{Bench, Inventory, Offers, Slot, set_content, wire};
use crate::loaded_chunks::LoadedChunks;

/// `minecraft:crafting` in the `minecraft:menu` registry (`reports/registries.json`).
const CRAFTING_MENU: i32 = 13;
/// `minecraft:merchant`, there too.
const MERCHANT_MENU: i32 = 20;
/// `minecraft:generic_9x3` and `minecraft:generic_9x6`, there too.
pub(super) const CHEST_MENU: i32 = 2;
const DOUBLE_CHEST_MENU: i32 = 5;
/// `minecraft:shulker_box`, there too.
const SHULKER_BOX_MENU: i32 = 21;
/// `minecraft:furnace`, `minecraft:blast_furnace` and `minecraft:smoker`, there too.
const FURNACE_MENU: i32 = 15;
const BLAST_FURNACE_MENU: i32 = 11;
const SMOKER_MENU: i32 = 23;
/// `minecraft:brewing_stand`, there too.
const BREWING_MENU: i32 = 12;
/// `minecraft:hopper`, there too.
const HOPPER_MENU: i32 = 17;
/// `minecraft:generic_3x3`, there too.
const SQUARE_MENU: i32 = 6;
/// `minecraft:crafter_3x3`, there too.
const CRAFTER_MENU: i32 = 7;
/// `minecraft:stonecutter`, there too.
const STONECUTTER_MENU: i32 = 25;
/// `minecraft:ui.stonecutter.take_result` in the sound registry.
const CUT_SOUND: &str = "minecraft:ui.stonecutter.take_result";
/// `minecraft:smithing`, there too.
const SMITHING_MENU: i32 = 22;
/// `minecraft:lectern`, there too.
const LECTERN_MENU: i32 = 18;
/// `minecraft:grindstone`, there too.
const GRINDSTONE_MENU: i32 = 16;
/// `levelEvent` of the sound of a grindstone used.
const GROUND_EVENT: i32 = 1042;
/// `minecraft:cartography_table`, there too.
const CARTOGRAPHY_MENU: i32 = 24;
/// `minecraft:loom`, there too.
const LOOM_MENU: i32 = 19;
const LOOM_SOUND: &str = "minecraft:ui.loom.take_result";
const CHART_SOUND: &str = "minecraft:ui.cartography_table.take_result";
/// `levelEvent` of the sound of a smithing table used (`SmithingMenu.onTake`).
const SMITHED_EVENT: i32 = 1044;
/// `AbstractContainerMenu.stillValid`: how much farther than a click a window stays open.
const STILL_VALID_BUFFER: f64 = 4.0;

#[derive(Debug, Default)]
pub(super) struct Window {
    /// `containerCounter`: the ID of the last window opened, 1 to 100.
    counter: i32,
    open: Option<Open>,
    /// Closed, their containers not yet told ([`Game::settle_openers`]).
    closed: Vec<Open>,
    /// The values of the open furnace, brewing stand or crafter as the client has them.
    data: Option<Vec<i32>>,
    /// The data slot of the open stonecutter, smithing table or loom as the client has it.
    selected: Option<i16>,
    /// The ten values of an enchanting table as sent.
    offers: Option<[i16; 10]>,
    /// The tick of the last sound of the open stonecutter: one a tick (`lastSoundTime`).
    sounded: Option<i64>,
    /// The profession of the villager when its window was opened.
    trade: i32,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Open {
    /// The villager of this entity ID.
    Trading(i32),
    Table(BlockPos),
    Stonecutter(BlockPos),
    Smithing(BlockPos),
    Loom(BlockPos),
    Grindstone(BlockPos),
    Anvil(BlockPos),
    Enchanting(BlockPos),
    Cartography(BlockPos),
    /// The ender chest looked into: what is shown is the player's own.
    Ender(BlockPos),
    /// A beacon: its one slot is for the payment.
    Beacon(BlockPos),
    /// The chest of the boat of this entity ID.
    Vehicle(i32),
    /// The lectern read: its book is the only slot, and no inventory is shown with it.
    Lectern(BlockPos),
    /// The containers shown, the right half of a double chest first, and their block.
    Container {
        first: BlockPos,
        second: Option<BlockPos>,
        block: Block,
    },
}

impl Open {
    fn parts(self) -> (Block, [Option<BlockPos>; 2]) {
        match self {
            // A villager, which is no block: the game looks at it itself.
            Self::Trading(_) => (Block::AIR, [None, None]),
            Self::Table(pos) => (Block::CRAFTING_TABLE, [Some(pos), None]),
            Self::Stonecutter(pos) => (Block::STONECUTTER, [Some(pos), None]),
            Self::Smithing(pos) => (Block::SMITHING_TABLE, [Some(pos), None]),
            Self::Loom(pos) => (Block::LOOM, [Some(pos), None]),
            Self::Grindstone(pos) => (Block::GRINDSTONE, [Some(pos), None]),
            // Any anvil will do: it wears into another block.
            Self::Anvil(pos) => (Block::ANVIL, [Some(pos), None]),
            Self::Enchanting(pos) => (Block::ENCHANTING_TABLE, [Some(pos), None]),
            Self::Cartography(pos) => (Block::CARTOGRAPHY_TABLE, [Some(pos), None]),
            Self::Ender(pos) => (Block::ENDER_CHEST, [Some(pos), None]),
            Self::Lectern(pos) => (Block::LECTERN, [Some(pos), None]),
            Self::Beacon(pos) => (Block::BEACON, [Some(pos), None]),
            Self::Vehicle(_) => (Block::CHEST, [None, None]),
            Self::Container {
                first,
                second,
                block,
            } => (block, [Some(first), second]),
        }
    }
}

impl Playing {
    /// `ServerPlayer.closeContainer`: the client is told, and the window is closed.
    fn close_window_of_server(&mut self) {
        let container_id = VarInt(self.window.counter);
        self.send(&Clientbound::ContainerClose(ContainerClose {
            container_id,
        }));
        self.close_container();
    }

    /// The ID of the open window, 0 for the inventory.
    /// The boat whose chest is open.
    pub(super) fn open_vehicle(&self) -> Option<i32> {
        match self.window.open {
            Some(Open::Vehicle(vehicle)) => Some(vehicle),
            _ => None,
        }
    }

    pub(super) fn window_id(&self) -> i32 {
        match self.window.open {
            Some(_) => self.window.counter,
            None => 0,
        }
    }

    /// `AbstractContainerMenu.stillValid`: the blocks are still there and close enough. The
    /// window of the inventory always is.
    pub(super) fn window_valid(&self, chunks: &LoadedChunks) -> bool {
        let Some(open) = self.window.open else {
            return true;
        };
        let (block, at) = open.parts();
        at.into_iter().flatten().all(|pos| {
            let there = chunks.block_state(pos.x, pos.y, pos.z);
            // A container put in its place with a loot table still to roll has no slots to show.
            let entity = chunks.block_entity([pos.x, pos.y, pos.z]);
            there.is_some_and(|state| match open {
                Open::Anvil(_) => anvil::is_anvil(state.block()),
                // A copper chest stays the one which was opened through any change of copper.
                _ => {
                    let there = state.block();
                    there == block || copper::is_chest(block) && copper::is_chest(there)
                }
            }) && (!matches!(open, Open::Lectern(_))
                || there.and_then(|state| state.get(properties::HAS_BOOK)) == Some(true))
                && entity.is_none_or(|entity| !container::awaits_loot(block, entity))
                && self.in_range(pos, STILL_VALID_BUFFER)
        })
    }

    /// The open window is closed (`doCloseContainer`): its stacks go back into the inventory.
    pub(super) fn forget_window(&mut self) {
        if let Some(open) = self.window.open.take() {
            self.window.closed.push(open);
            self.body.equipment.show_window(0);
        }
    }
}

impl Playing {
    /// `broadcastChanges` of the data slot of the open stonecutter, smithing table or loom: sent when
    /// the window opens, then when it changes. After the content, which a client reads first.
    pub(super) fn send_bench_data(&mut self) {
        self.send_offers();
        if !matches!(
            self.window.open,
            Some(Open::Stonecutter(_) | Open::Smithing(_) | Open::Loom(_) | Open::Anvil(_))
        ) {
            return;
        }
        let inventory = self.player.changed_inventory();
        let Some(selected) = inventory.and_then(Inventory::data_slot) else {
            return;
        };
        if self.window.selected.replace(selected) != Some(selected) {
            self.send(&Clientbound::ContainerSetData(ContainerSetData {
                container_id: VarInt(self.window.counter),
                id: 0,
                value: selected,
            }));
        }
    }
}

impl Playing {
    /// The window and the place of the lectern being read.
    pub(super) fn reading(&self) -> Option<(i32, BlockPos)> {
        match self.window.open {
            Some(Open::Lectern(pos)) => Some((self.window.counter, pos)),
            _ => None,
        }
    }

    pub(super) fn send_page(&mut self, window: i32, page: i32) {
        self.send(&Clientbound::ContainerSetData(ContainerSetData {
            container_id: VarInt(window),
            id: 0,
            value: page as i16,
        }));
    }

    /// `openMenu` of a lectern: the screen, its book and the page.
    pub(super) fn open_reader(&mut self, pos: BlockPos, title: &Text, book: &Slot, page: i32) {
        let mut bytes = Vec::new();
        if blazerod_nbt::write_network(Some(&title.to_nbt()), &mut bytes).is_err() {
            return;
        }
        if self.window.open.is_some() {
            let container_id = VarInt(self.window.counter);
            self.send(&Clientbound::ContainerClose(ContainerClose {
                container_id,
            }));
            self.close_container();
        }
        self.window.counter = self.window.counter % 100 + 1;
        self.window.open = Some(Open::Lectern(pos));
        let window = self.window.counter;
        self.send(&Clientbound::OpenScreen(OpenScreen {
            container_id: VarInt(window),
            menu: VarInt(LECTERN_MENU),
            title: RawNbt(&bytes),
        }));
        // A book from a file may be larger than a frame: it is cut as a menu is.
        let mut shown = [wire(book)];
        if crate::inventory::fit(&mut shown, crate::inventory::MAX_CONTENT).is_err() {
            return;
        }
        let content = set_content(window, 0, shown.to_vec(), ItemStack::EMPTY);
        if let Ok(out) = content {
            self.out.push(out);
        }
        self.send_page(window, page);
    }

    /// Where the open enchanting table is.
    pub(super) fn table(&self) -> Option<BlockPos> {
        match self.window.open {
            Some(Open::Enchanting(pos)) => Some(pos),
            _ => None,
        }
    }

    /// The same for the ten values of an enchanting table.
    fn send_offers(&mut self) {
        if !matches!(self.window.open, Some(Open::Enchanting(_))) {
            return;
        }
        let inventory = self.player.changed_inventory();
        let Some(data) = inventory.and_then(Inventory::offer_data) else {
            return;
        };
        let was = self.window.offers.replace(data);
        let container_id = VarInt(self.window.counter);
        for (id, value) in (0..).zip(data) {
            if was.is_none_or(|was| was[usize::from(id as u16)] != value) {
                self.send(&Clientbound::ContainerSetData(ContainerSetData {
                    container_id,
                    id,
                    value,
                }));
            }
        }
    }
}

/// The containers which a click on the one at `pos` opens, the right half of a double chest
/// first (`ChestBlock.combine`). `None` for a chest under a block which conducts redstone, or
/// whose other half is.
fn halves(
    chunks: &LoadedChunks,
    pos: BlockPos,
    state: BlockState,
) -> Option<(BlockPos, Option<BlockPos>)> {
    // Chests alone stay shut under a block.
    if matches!(
        state.block().class(),
        "BarrelBlock" | "DropperBlock" | "DispenserBlock" | "ShulkerBoxBlock" | "CrafterBlock"
    ) || container::has_tick(state.block())
    {
        return Some((pos, None));
    }
    let blocked = |at: BlockPos| {
        let above = chunks.block_state(at.x, at.y + 1, at.z);
        above.is_some_and(BlockState::redstone_conductor)
    };
    if blocked(pos) {
        return None;
    }
    let (kind, towards) = connected(state)?;
    if kind == properties::Type::Single {
        return Some((pos, None));
    }
    let [x, y, z] = towards.from([pos.x, pos.y, pos.z]);
    let other = BlockPos { x, y, z };
    let joined = chunks.block_state(x, y, z).is_some_and(|beside| {
        beside.block() == state.block()
            && connected(beside).is_some_and(|(half, back)| {
                half != properties::Type::Single && half != kind && back == towards.opposite()
            })
    });
    if !joined {
        return Some((pos, None));
    }
    if blocked(other) {
        return None;
    }
    Some(match kind {
        properties::Type::Right => (pos, Some(other)),
        _ => (other, Some(pos)),
    })
}

/// `CustomName` of the entry of a container, if it reads as a component.
fn custom_name(entity: Option<&Compound>) -> Option<Text> {
    Text::from_nbt(entity?.get("CustomName")?).0
}

/// Whether the entry has a lock (`LockCode.NO_LOCK` is an empty predicate). The predicate is not
/// evaluated: nothing unlocks.
fn locked(entity: Option<&Compound>) -> bool {
    let lock = entity.and_then(|entity| entity.get("lock"));
    lock.is_some_and(|lock| !matches!(lock, Tag::Compound(lock) if lock.is_empty()))
}

impl Game {
    /// `openMenu` of the crafting table at `pos` (`CraftingTableBlock.useWithoutItem`).
    pub(super) fn open_table(&mut self, id: i32, pos: BlockPos) {
        let title = Text::translatable("container.crafting");
        self.open_menu(id, CRAFTING_MENU, &title, Open::Table(pos), &mut []);
    }

    /// `openMenu` of the stonecutter at `pos` (`StonecutterBlock.useWithoutItem`).
    pub(super) fn open_stonecutter(&mut self, id: i32, pos: BlockPos) {
        let title = Text::translatable("container.stonecutter");
        let open = Open::Stonecutter(pos);
        self.open_menu(id, STONECUTTER_MENU, &title, open, &mut []);
    }

    /// `openMenu` of the smithing table at `pos` (`SmithingTableBlock.useWithoutItem`).
    pub(super) fn open_smithing(&mut self, id: i32, pos: BlockPos) {
        let title = Text::translatable("container.upgrade");
        self.open_menu(id, SMITHING_MENU, &title, Open::Smithing(pos), &mut []);
    }

    /// `openMenu` of the loom at `pos` (`LoomBlock.useWithoutItem`).
    pub(super) fn open_loom(&mut self, id: i32, pos: BlockPos) {
        let title = Text::translatable("container.loom");
        self.open_menu(id, LOOM_MENU, &title, Open::Loom(pos), &mut []);
    }

    /// `openMenu` of the grindstone at `pos` (`GrindstoneBlock.useWithoutItem`).
    pub(super) fn open_grindstone(&mut self, id: i32, pos: BlockPos) {
        let title = Text::translatable("container.grindstone_title");
        let open = Open::Grindstone(pos);
        self.open_menu(id, GRINDSTONE_MENU, &title, open, &mut []);
    }

    /// `openMenu` of the cartography table at `pos` (`CartographyTableBlock.useWithoutItem`).
    pub(super) fn open_cartography(&mut self, id: i32, pos: BlockPos) {
        let title = Text::translatable("container.cartography_table");
        let open = Open::Cartography(pos);
        self.open_menu(id, CARTOGRAPHY_MENU, &title, open, &mut []);
    }

    /// `onTake` of the result of a grindstone: the orbs and the sound.
    fn ground(&mut self, pos: BlockPos, worth: i32) {
        if worth > 0 {
            let half = worth.saturating_add(1) / 2;
            let amount = half.saturating_add(self.entities.random.next_int_bounded(half));
            let centre = [pos.x, pos.y, pos.z].map(|c| f64::from(c) + 0.5);
            self.award_experience(centre, [0.0; 3], amount);
        }
        self.level_event(GROUND_EVENT, [pos.x, pos.y, pos.z], 0);
    }

    /// After a click of `id`: what was taken from a stonecutter or a loom is heard, once a tick,
    /// and every result of a smithing table.
    pub(super) fn sound_of_taking(&mut self, id: i32) {
        let time = self.time;
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.player.changed_inventory().is_none() {
            return;
        }
        match playing.window.open {
            Some(Open::Smithing(pos)) => {
                for _ in 0..playing.player.inventory_mut().take_smithed() {
                    self.level_event(SMITHED_EVENT, [pos.x, pos.y, pos.z], 0);
                }
            }
            Some(Open::Grindstone(pos)) => {
                if let Some(worth) = playing.player.inventory_mut().take_ground() {
                    self.ground(pos, worth);
                }
            }
            Some(Open::Enchanting(pos)) => {
                if let Some(levels) = playing.player.inventory_mut().take_enchanted() {
                    self.enchanted(id, pos, levels);
                }
            }
            Some(Open::Anvil(pos)) => {
                if let Some(levels) = playing.player.inventory_mut().take_forged() {
                    self.forged(id, pos, levels);
                }
            }
            Some(Open::Table(_)) => {
                let (made, _) = playing.player.inventory_mut().take_charted();
                self.maps.draw_up(&made);
            }
            Some(open @ (Open::Stonecutter(pos) | Open::Loom(pos) | Open::Cartography(pos))) => {
                let inventory = playing.player.inventory_mut();
                let (taken, name) = match open {
                    Open::Loom(_) => (inventory.take_woven(), LOOM_SOUND),
                    Open::Cartography(_) => {
                        let (made, taken) = inventory.take_charted();
                        self.maps.draw_up(&made);
                        (taken, CHART_SOUND)
                    }
                    _ => (inventory.take_cut(), CUT_SOUND),
                };
                if !taken || playing.window.sounded.replace(time) == Some(time) {
                    return;
                }
                let centre = [pos.x, pos.y, pos.z].map(|c| f64::from(c) + 0.5);
                if let Some(sound) = openers::sound(name) {
                    self.play_sound(None, centre, sound, BLOCKS_SOURCE, 1.0, 1.0);
                }
            }
            _ => {}
        }
    }

    /// `useWithoutItem` of a barrel or a chest.
    pub(super) fn open_container(&mut self, id: i32, pos: BlockPos, state: BlockState) {
        let Some((first, second)) = halves(&self.chunks, pos, state) else {
            return;
        };
        if state.block().class() == "ShulkerBoxBlock" && !self.lid_room(id, pos, state) {
            return;
        }
        // A locked one too (`ChestBlock.useWithoutItem`).
        if has_tag(state.block(), GUARDED) {
            self.anger_piglins(id, true);
        }
        let at = |pos: BlockPos| [pos.x, pos.y, pos.z];
        let entity = |pos| self.chunks.block_entity(at(pos));
        let mut entities = vec![entity(first)];
        entities.extend(second.map(entity));
        let name = entities.iter().find_map(|&entity| custom_name(entity));
        let furnace = FurnaceKind::of(state.block());
        let title = name.unwrap_or_else(|| {
            Text::translatable(match (furnace, state.block().class()) {
                (None, "BrewingStandBlock") => "container.brewing",
                (Some(FurnaceKind::Furnace), _) => "container.furnace",
                (Some(FurnaceKind::BlastFurnace), _) => "container.blast_furnace",
                (Some(FurnaceKind::Smoker), _) => "container.smoker",
                _ if second.is_some() => "container.chestDouble",
                (None, "BarrelBlock") => "container.barrel",
                (None, "CrafterBlock") => "container.crafter",
                (None, "HopperBlock") => "container.hopper",
                (None, "DropperBlock") => "container.dropper",
                (None, "DispenserBlock") => "container.dispenser",
                (None, "ShulkerBoxBlock") => "container.shulkerBox",
                (None, _) => "container.chest",
            })
        });
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let spectator = playing.player.game_mode == GameType::Spectator;
        if !spectator && entities.iter().any(|&entity| locked(entity)) {
            // From between the halves of a double chest.
            let mut centre = at(first).map(|c| f64::from(c) + 0.5);
            let beside = second.and_then(|_| self.chunks.block_state(first.x, first.y, first.z));
            if let Some((_, towards)) = beside.and_then(connected) {
                for (centre, step) in centre.iter_mut().zip(towards.from([0; 3])) {
                    *centre += f64::from(step) / 2.0;
                }
            }
            self.refuse_locked(id, centre, title);
            return;
        }
        // `createMenu`: a spectator does not draw the loot.
        if !spectator {
            // The search of a map is not over: the container opens at a later click.
            let mut awaited = false;
            for pos in [Some(first), second].into_iter().flatten() {
                awaited |= self.hunt(at(pos), true);
            }
            if awaited {
                return;
            }
            for pos in [Some(first), second].into_iter().flatten() {
                self.unpack_loot(pos, Some(id));
            }
        }
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let mut held = Vec::new();
        for pos in [Some(first), second].into_iter().flatten() {
            let Some(slots) = self.chunks.container(at(pos)) else {
                // A table which is not drawn: nothing of it is to be lost.
                if spectator {
                    let message = Text::translatable("container.spectatorCantOpen");
                    if let Ok(out) = system_overlay(&message.color(Color::RED)) {
                        playing.out.push(out);
                    }
                }
                log::debug!("The loot table of {pos:?} is not drawn: it stays shut");
                return;
            };
            held.extend_from_slice(slots);
        }
        let menu = match (furnace, second) {
            (Some(FurnaceKind::Furnace), _) => FURNACE_MENU,
            (Some(FurnaceKind::BlastFurnace), _) => BLAST_FURNACE_MENU,
            (Some(FurnaceKind::Smoker), _) => SMOKER_MENU,
            (None, Some(_)) => DOUBLE_CHEST_MENU,
            (None, None) if state.block() == Block::BREWING_STAND => BREWING_MENU,
            (None, None) if state.block() == Block::HOPPER => HOPPER_MENU,
            (None, None) if state.block() == Block::CRAFTER => CRAFTER_MENU,
            (None, None) if matches!(state.block(), Block::DROPPER | Block::DISPENSER) => {
                SQUARE_MENU
            }
            (None, None) if state.block().class() == "ShulkerBoxBlock" => SHULKER_BOX_MENU,
            (None, None) => CHEST_MENU,
        };
        let open = Open::Container {
            first,
            second,
            block: state.block(),
        };
        self.open_menu(id, menu, &title, open, &mut held);
        self.share_containers(open, &held);
    }

    /// `ShulkerBoxBlock.canOpen`: an open lid, or no block where the half of it goes which
    /// comes out.
    fn lid_room(&mut self, id: i32, pos: BlockPos, state: BlockState) -> bool {
        let at = [pos.x, pos.y, pos.z];
        if self.chunks.openers(at).is_some_and(|count| *count > 0) {
            return true;
        }
        let Some(facing) = state.get(properties::FACING).map(Direction::of) else {
            return true;
        };
        let mut lid = Bounds {
            min: at.map(f64::from),
            max: at.map(|c| f64::from(c) + 1.0),
        };
        let step = facing.from([0; 3]);
        for (axis, step) in step.into_iter().enumerate() {
            if step > 0 {
                (lid.min[axis], lid.max[axis]) = (lid.max[axis], lid.max[axis] + 0.5);
            } else if step < 0 {
                (lid.min[axis], lid.max[axis]) = (lid.min[axis] - 0.5, lid.min[axis]);
            }
        }
        lid.min = lid.min.map(|c| c + 1e-6);
        lid.max = lid.max.map(|c| c - 1e-6);
        let Some(playing) = self.players.get(&id) else {
            return false;
        };
        let (mover, view) = (playing.mover(), View::new(&self.chunks));
        !self.collider.touches(&view, mover, lid)
    }

    /// `sendChestLockedNotifications`: the message and the sound of what is locked.
    fn refuse_locked(&mut self, id: i32, centre: [f64; 3], title: Text) {
        let message = Text::translatable("container.isLocked").arg(title);
        if let (Ok(out), Some(playing)) = (system_overlay(&message), self.players.get_mut(&id)) {
            playing.out.push(out);
        }
        if let Some(sound) = openers::sound("minecraft:block.chest.locked") {
            self.play_sound(None, centre, sound, BLOCKS_SOURCE, 1.0, 1.0);
        }
    }

    /// `useWithoutItem` of an ender chest: nothing under a block which conducts redstone, and
    /// nothing for a spectator, its block entity being no menu.
    pub(super) fn open_ender_chest(&mut self, id: i32, pos: BlockPos) {
        let above = self.chunks.block_state(pos.x, pos.y + 1, pos.z);
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        if above.is_some_and(BlockState::redstone_conductor)
            || playing.player.game_mode == GameType::Spectator
        {
            return;
        }
        let mut held = playing.player.inventory().ender;
        let title = Text::translatable("container.enderchest");
        self.open_menu(id, CHEST_MENU, &title, Open::Ender(pos), &mut held);
        self.anger_piglins(id, true);
    }

    /// `ServerPlayer.openMenu`, `held` being what the containers shown hold.
    pub(super) fn open_menu(
        &mut self,
        id: i32,
        menu: i32,
        title: &Text,
        open: Open,
        held: &mut [Slot],
    ) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let mut bytes = Vec::new();
        if blazerod_nbt::write_network(Some(&title.to_nbt()), &mut bytes).is_err() {
            return;
        }
        // `openMenu` closes the window already open first, and says so.
        if playing.window.open.is_some() {
            playing.send(&Clientbound::ContainerClose(ContainerClose {
                container_id: VarInt(playing.window.counter),
            }));
            if let Some(old) = playing.window.open.take() {
                playing.window.closed.push(old);
            }
        }
        // The containers are told as the menu is made, before the client is told of it.
        self.settle_openers(id);
        let disabled = disabled_of(&mut self.chunks, open);
        self.start_open(id, open);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let selected = playing.player.selected_slot.into();
        let table = Bench::Enchanting(Offers::new(playing.player.xp_seed));
        let inventory = playing.player.inventory_mut();
        let left = match open {
            Open::Table(_) => inventory.open_bench(selected, Bench::Table),
            Open::Stonecutter(_) => inventory.open_bench(selected, Bench::stonecutter()),
            Open::Smithing(_) => inventory.open_bench(selected, Bench::Smithing { taken: 0 }),
            Open::Loom(_) => inventory.open_bench(selected, Bench::loom()),
            Open::Grindstone(_) => {
                inventory.open_bench(selected, Bench::Grindstone { taken: None })
            }
            Open::Cartography(_) => inventory.open_bench(selected, Bench::Cartography),
            Open::Anvil(_) => inventory.open_bench(selected, Bench::Anvil(Default::default())),
            Open::Enchanting(_) => inventory.open_bench(selected, table),
            Open::Ender(_) | Open::Vehicle(_) => inventory.open_container(selected, held),
            Open::Lectern(_) => Vec::new(),
            Open::Beacon(_) => {
                let left = inventory.open_container(selected, held);
                inventory.beacon = true;
                left
            }
            Open::Trading(_) => inventory.open_bench(selected, Bench::Trading),
            Open::Container { block, .. } => {
                let left = inventory.open_container(selected, held);
                inventory.furnace = FurnaceKind::of(block);
                inventory.brewing = block == Block::BREWING_STAND;
                inventory.boxed = block.class() == "ShulkerBoxBlock";
                inventory.crafter = disabled;
                left
            }
        };
        for stack in left {
            playing.drop_item(stack, false);
        }
        playing.window.counter = playing.window.counter % 100 + 1;
        playing.window.open = Some(open);
        playing.window.data = None;
        playing.window.selected = None;
        playing.window.offers = None;
        playing.window.sounded = None;
        let container_id = VarInt(playing.window.counter);
        playing.send(&Clientbound::OpenScreen(OpenScreen {
            container_id,
            menu: VarInt(menu),
            title: RawNbt(&bytes),
        }));
        playing.body.equipment.show_window(container_id.0);
        self.spawn_tosses(id);
    }

    /// Puts `held` in the containers of `open`. True if what one of them holds changed.
    fn share_containers(&mut self, open: Open, held: &[Slot]) -> bool {
        let (_, at) = open.parts();
        let halves = at.into_iter().flatten().zip(held.chunks(container::SLOTS));
        halves.fold(false, |changed, (pos, slots)| {
            self.chunks.set_container([pos.x, pos.y, pos.z], slots) || changed
        })
    }

    /// Before a click of `id`: their window gets what its containers hold now.
    pub(super) fn show_containers(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        // An ender chest changes by the clicks of its player alone: nothing to read again.
        if let Some(Open::Vehicle(vehicle)) = playing.window.open {
            self.show_cargo(id, vehicle);
            return;
        }
        let Some(open @ Open::Container { .. }) = playing.window.open else {
            return;
        };
        if !playing.window_valid(&self.chunks) {
            return;
        }
        let mut held = Vec::new();
        for pos in open.parts().1.into_iter().flatten() {
            let slots = self.chunks.container([pos.x, pos.y, pos.z]);
            held.extend_from_slice(slots.unwrap_or_default());
        }
        let inventory = playing.player.inventory_mut();
        inventory.crafter = disabled_of(&mut self.chunks, open);
        inventory.show_container(&mut held);
        self.share_containers(open, &held);
    }

    /// After a click of `id`: what their window holds goes back into the containers, and those
    /// who look into one of them see it.
    pub(super) fn keep_containers(&mut self, id: i32, taking: bool) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if let Some(Open::Vehicle(vehicle)) = playing.window.open {
            self.keep_cargo(id, vehicle);
            return;
        }
        let Some(open @ (Open::Container { .. } | Open::Ender(_))) = playing.window.open else {
            return;
        };
        if !playing.window_valid(&self.chunks) {
            return;
        }
        if let Open::Ender(_) = open {
            let inventory = playing.player.inventory_mut();
            inventory.ender = inventory.container_slots().to_vec();
            return;
        }
        let held = playing.player.inventory_mut().container_slots().to_vec();
        let (block, at) = open.parts();
        // What leaves the result slot of a furnace pays its experience (`FurnaceResultSlot`).
        let furnace = FurnaceKind::of(block).and(at[0]);
        let furnace = furnace.map(|pos| [pos.x, pos.y, pos.z]);
        let count = |slot: Option<&Slot>| match slot {
            Some(Slot::Stack(stack)) => stack.count,
            _ => 0,
        };
        let taken = furnace.filter(|_| taking).and_then(|pos| {
            let was = self.chunks.container(pos).and_then(|held| held.get(RESULT));
            let gone = count(was) - count(held.get(RESULT));
            let Some(Slot::Stack(stack)) = was else {
                return None;
            };
            (gone > 0).then_some((pos, stack.kind.item, gone))
        });
        if !self.share_containers(open, &held) {
            return;
        }
        if let Some((pos, item, count)) = taken {
            if let Some(playing) = self.players.get_mut(&id) {
                playing.count_entry(StatType::CRAFTED, item.id(), count);
            }
            self.award_furnace(id, pos);
        }
        self.show_to_viewers(at, Some(id));
    }

    /// Those who look into one of the containers `at`, but `except`, see what it holds now.
    pub(super) fn show_to_viewers(&mut self, at: [Option<BlockPos>; 2], except: Option<i32>) {
        let watches = |open: Open| {
            let theirs = open.parts().1;
            theirs.iter().flatten().any(|pos| at.contains(&Some(*pos)))
        };
        let others = self.players.iter().filter(|&(&other, playing)| {
            Some(other) != except && playing.window.open.is_some_and(watches)
        });
        for other in others.map(|(&other, _)| other).collect::<Vec<_>>() {
            self.show_containers(other);
            if let Some(playing) = self.players.get_mut(&other) {
                playing.body.equipment.touch();
            }
        }
    }

    /// `awardUsedRecipesAndPopExperience`: the orbs appear where the one who takes stands.
    fn award_furnace(&mut self, id: i32, pos: [i32; 3]) {
        let random = &mut self.entities.random;
        let points = self.chunks.furnace_experience(pos, || random.next_float());
        if let Some(playing) = self.players.get(&id) {
            let at = playing.player.position;
            self.award_experience(at, [0.0; 3], points);
        }
    }

    /// `broadcastChanges` of the values of the open furnaces and brewing stands: all of them when the window opens,
    /// then those which change.
    pub(super) fn send_container_data(&mut self) {
        for playing in self.players.values_mut() {
            let (first, block) = match playing.window.open {
                Some(Open::Container { first, block, .. }) => (first, block),
                Some(Open::Beacon(first)) => (first, Block::BEACON),
                _ => continue,
            };
            let pos = [first.x, first.y, first.z];
            let now = if block == Block::BEACON {
                let levels = self.beacons.get(&pos).map_or(0, |beacon| beacon.levels);
                let entry = self.chunks.worker_entry(pos);
                // `encodeEffect`: the id and one, 0 for none.
                let effect = |key| {
                    let effect = entry.and_then(|entry| beacons::kept(entry, key));
                    effect.map_or(0, |effect| i32::from(effect.id()) + 1)
                };
                vec![levels, effect("primary_effect"), effect("secondary_effect")]
            } else if block == Block::CRAFTER {
                // Each slot turned off, then whether it has a signal.
                let disabled = self.chunks.disabled_slots(pos);
                let slots = (0..9).map(|slot| i32::from(disabled >> slot & 1));
                let state = self.chunks.block_state(pos[0], pos[1], pos[2]);
                let signal = state.and_then(|state| state.get(properties::TRIGGERED));
                slots.chain([i32::from(signal == Some(true))]).collect()
            } else if container::ticks(block) {
                let Some(data) = self.chunks.container_data(pos) else {
                    continue;
                };
                data.to_vec()
            } else {
                continue;
            };
            let was = playing.window.data.replace(now.clone());
            let container_id = VarInt(playing.window.counter);
            for (index, value) in now.into_iter().enumerate() {
                let id = index as i16;
                if was
                    .as_ref()
                    .is_none_or(|was| was.get(index) != Some(&value))
                {
                    playing.send(&Clientbound::ContainerSetData(ContainerSetData {
                        container_id,
                        id,
                        value: value as i16,
                    }));
                }
            }
        }
    }

    /// `handleContainerSlotStateChanged`: a slot of the open crafter turned on or off.
    pub(super) fn change_slot_state(&mut self, id: i32, container: i32, slot: i32, enabled: bool) {
        let Some(playing) = self.players.get(&id) else {
            return;
        };
        if playing.player.game_mode == GameType::Spectator
            || container != playing.window_id()
            || !playing.window_valid(&self.chunks)
        {
            return;
        }
        let Some(Open::Container { first, block, .. }) = playing.window.open else {
            return;
        };
        let Ok(slot) = usize::try_from(slot) else {
            return;
        };
        let pos = [first.x, first.y, first.z];
        // Whoever looks reads it at the next tick, and again before a click.
        if block == Block::CRAFTER {
            self.chunks.set_slot_state(pos, slot, enabled);
        }
    }

    /// `ServerPlayer.tick`: a window whose table is gone or too far is closed.
    pub(super) fn close_invalid_windows(&mut self) {
        let gone = self.lost_cargos();
        let mut closed = Vec::new();
        for (&id, playing) in &mut self.players {
            if playing.window_valid(&self.chunks)
                && !gone.contains(&id)
                && !trading::trader_gone(&self.entities.store, playing)
            {
                continue;
            }
            playing.close_window_of_server();
            closed.push(id);
        }
        for id in closed {
            self.settle_openers(id);
            self.spawn_tosses(id);
        }
    }
}

/// The slots turned off of the crafter which `open` shows, if it shows one.
fn disabled_of(chunks: &mut LoadedChunks, open: Open) -> Option<u16> {
    match open {
        Open::Container {
            first,
            block: Block::CRAFTER,
            ..
        } => Some(chunks.disabled_slots([first.x, first.y, first.z])),
        _ => None,
    }
}

pub(in crate::game) mod anvil;
mod beacon;
mod enchanting;
mod trading;
pub(in crate::game) use enchanting::bookshelves;
#[cfg(test)]
mod anvil_tests;
#[cfg(test)]
mod career_tests;
#[cfg(test)]
mod cartography_tests;
#[cfg(test)]
mod container_tests;
#[cfg(test)]
mod crafter_tests;
#[cfg(test)]
mod enchanting_tests;
#[cfg(test)]
mod ender_tests;
#[cfg(test)]
mod grindstone_tests;
#[cfg(test)]
mod loom_tests;
#[cfg(test)]
mod loot_tests;
#[cfg(test)]
mod opener_tests;
mod openers;
#[cfg(test)]
mod shulker_tests;
#[cfg(test)]
mod smithing_tests;
#[cfg(test)]
mod stonecutter_tests;
#[cfg(test)]
mod sync_tests;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod trading_tests;
#[cfg(test)]
mod treasure_tests;
