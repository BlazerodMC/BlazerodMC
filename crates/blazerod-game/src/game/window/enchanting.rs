//! The enchanting table in the world: its window, the bookshelves around it and what an
//! enchantment costs its player.

use blazerod_protocol::BlockPos;
use blazerod_text::Text;
use blazerod_worldgen::random::RandomSource;

use super::openers::sound;
use super::{Open, custom_name};
use crate::block::has_tag;
use crate::collision::BlockView as _;
use crate::game::Game;
use crate::game::place::BLOCKS_SOURCE;
use crate::loaded_chunks::LoadedChunks;

/// The ID of its menu type (`MenuType.ENCHANTMENT`).
const MENU: i32 = 14;

/// The bookshelves which count for the table at `pos` (`BOOKSHELF_OFFSETS`,
/// `isValidBookShelf`): those two blocks away, level with it or one above, with nothing but
/// what a block may replace halfway.
pub(in crate::game) fn bookshelves(chunks: &LoadedChunks, pos: BlockPos) -> u32 {
    let at = |x, y, z| chunks.block_state(pos.x + x, pos.y + y, pos.z + z);
    let mut found = 0;
    for y in 0..=1 {
        for x in -2i32..=2 {
            for z in -2i32..=2 {
                if x.abs() != 2 && z.abs() != 2 {
                    continue;
                }
                let shelf = at(x, y, z).is_some_and(|state| {
                    has_tag(state.block(), "minecraft:enchantment_power_provider")
                });
                // Halfway, rounded towards the table.
                let between = at(x / 2, y, z / 2);
                let open = between.is_some_and(|state| {
                    has_tag(state.block(), "minecraft:enchantment_power_transmitter")
                });
                found += u32::from(shelf && open);
            }
        }
    }
    found
}

impl Game {
    /// `openMenu` of the enchanting table at `pos` (`EnchantingTableBlock.useWithoutItem`).
    pub(in crate::game) fn open_enchanting(&mut self, id: i32, pos: BlockPos) {
        let entity = self.chunks.block_entity([pos.x, pos.y, pos.z]);
        let title = custom_name(entity).unwrap_or_else(|| Text::translatable("container.enchant"));
        // `XpSeed`: a player read from a file without one gets one.
        if let Some(playing) = self.players.get_mut(&id)
            && playing.player.xp_seed == 0
            && playing.player.loaded()
        {
            playing.player.xp_seed = self.entities.random.next_int();
        }
        self.open_menu(id, MENU, &title, Open::Enchanting(pos), &mut []);
    }

    /// `clickMenuButton`, once the item is enchanted: the levels, the new seed and the sound.
    pub(super) fn enchanted(&mut self, id: i32, pos: BlockPos, levels: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.player.give_levels(-levels);
        let seed = self.entities.random.next_int();
        playing.player.xp_seed = seed;
        playing.player.inventory_mut().seed_table(seed);
        let centre = [pos.x, pos.y, pos.z].map(|c| f64::from(c) + 0.5);
        let pitch = self.entities.random.next_float() * 0.1 + 0.9;
        if let Some(sound) = sound("minecraft:block.enchantment_table.use") {
            self.play_sound(None, centre, sound, BLOCKS_SOURCE, 1.0, pitch);
        }
    }
}
