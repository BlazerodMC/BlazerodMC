//! Simulation. For now: chunk tickets and their levels, the players in the world, the chunks they
//! see, sending them in batches and turning a chunk into its packets, a player's state, file,
//! inventory and appearance, what players see of each other, and loot tables.

#![forbid(unsafe_code)]

pub mod advancements;
pub mod armor_stand;
pub mod arrow;
pub mod block;
mod block_data;
mod block_entity;
pub mod boat;
pub mod bobber;
pub mod body;
pub mod bolt;
pub mod brewing;
pub mod campfire;
pub mod chunk_levels;
pub mod chunk_packet;
pub mod chunk_tickets;
pub mod chunk_view;
pub mod cloud;
pub mod collision;
pub mod command;
pub mod container;
pub mod crafting;
pub mod effect;
mod enchantment;
mod end_crystal;
pub mod entities;
pub mod entity_data;
pub mod experience_orb;
mod falling;
pub mod fireball;
mod fluid;
pub mod furnace;
pub mod game;
pub mod generation;
pub mod hanging;
pub mod inventory;
pub mod item_entity;
pub mod items;
pub mod loaded_chunks;
/// The capture of the log that `blazerod-world` uses in its tests.
#[cfg(test)]
#[path = "../../blazerod-world/src/logged.rs"]
#[expect(dead_code, reason = "not all of it is used here")]
mod logged;
pub mod loot;
pub mod map;
mod minecart;
pub mod mirror;
pub mod mob;
mod ominous_item;
pub mod player;
pub mod player_chunks;
mod post_processing;
mod raycast;
pub mod recipe_book;
pub mod respawn;
pub mod rocket;
mod sign;
pub mod spawn;
mod spawner;
pub mod stats;
pub mod thrown;
mod timeline;
mod tnt;
pub mod tool;
pub mod tracker;
mod trial_spawner;
mod vault;
pub mod wind_charge;
mod world_change;

/// The levels which the data a client or a command brings, and the world keeps, may nest. A
/// value lies deeper in a file than it came (a stack in a player, in a chest, in a box in that
/// chest): the rest of the levels which are read is for what holds it.
pub(crate) const MAX_KEPT_DEPTH: usize = 256;
