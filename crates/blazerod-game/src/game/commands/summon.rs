//! `SummonCommand`.

use super::rotate::Stance;
use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};
use blazerod_text::Text;
use blazerod_world::save::Difficulty;

use super::kill::{display_name, item_display_name, mob_name};
use super::{ConsoleOutput, Source};
use crate::command::{ArgumentType, Tree, Value, Vec3};
use crate::entities::Entity;
use crate::game::Game;
use crate::mob::Species;

/// `Level.isInSpawnableBounds`.
const HEIGHT_LIMIT: i64 = 20_000_000;
const WIDTH_LIMIT: i64 = 30_000_000;

pub(super) fn register(tree: &mut Tree<super::Action>, root: usize) {
    let summon = tree.literal(root, "summon");
    tree.require(summon, 2);
    let kind = tree.argument(summon, "entity", ArgumentType::EntityType);
    tree.executes(kind, super::Action::Summon);
    let pos = tree.argument(kind, "pos", ArgumentType::Vec3);
    tree.executes(pos, super::Action::Summon);
    let nbt = tree.argument(pos, "nbt", ArgumentType::Compound);
    tree.executes(nbt, super::Action::Summon);
}

fn spawnable(position: [f64; 3]) -> bool {
    let [x, y, z] = position.map(|c| c.floor() as i64);
    (-HEIGHT_LIMIT..HEIGHT_LIMIT).contains(&y)
        && [x, z]
            .iter()
            .all(|c| (-WIDTH_LIMIT..WIDTH_LIMIT).contains(c))
}

impl Game {
    /// `summon <entity> [<pos>] [<nbt>]`.
    pub(super) fn summon_command(
        &mut self,
        source: &Source,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let (mut kind, mut pos, mut nbt) = (None, None, None);
        for (_, value) in arguments {
            match value {
                Value::EntityType(found) => kind = Some(*found),
                Value::Vec3(found) => pos = Some(*found),
                Value::Compound(found) => nbt = Some(found.as_ref()),
                _ => {}
            }
        }
        let Some(kind) = kind else {
            return;
        };
        match self.summon(source, kind, pos, nbt) {
            Ok(name) => {
                let message = Text::translatable("commands.summon.success").arg(name);
                self.reply(source, &message, output);
                if source.informs_admins {
                    self.inform_ops(source, message, output);
                }
            }
            Err(error) => self.fail(source, error, output),
        }
    }

    /// The display name of what was summoned, or why nothing was.
    fn summon(
        &mut self,
        source: &Source,
        kind: EntityType,
        pos: Option<Vec3>,
        nbt: Option<&Compound>,
    ) -> Result<Text, Text> {
        // `canSummon`.
        if matches!(kind.name(), "minecraft:player" | "minecraft:fishing_bobber") {
            let refused = Text::translatable("entity.not_summonable");
            return Err(refused.arg(Text::literal(kind.name())));
        }
        let Stance {
            position: at,
            rotation: turned,
            ..
        } = self.stance(source);
        let position = pos.map_or(at, |pos| pos.place(at, turned));
        if !spawnable(position) {
            return Err(Text::translatable("commands.summon.invalidPosition"));
        }
        let failed = || Text::translatable("commands.summon.failed");
        let species = Species::of(kind.name());
        let peaceful = self.rules.difficulty == Difficulty::Peaceful;
        if peaceful && species.is_some_and(|species| !species.peaceful) {
            return Err(Text::translatable("commands.summon.failed.peaceful"));
        }
        // Without data, a creature is made as `finalizeSpawn` does.
        let entity = if let (None, Some(species)) = (nbt, species) {
            Entity::from(self.new_mob(species, position))
        } else {
            let mut data = nbt.cloned().unwrap_or_default();
            // Passengers are not made.
            if data.get("Passengers").is_some() {
                return Err(failed());
            }
            // An item entity without a stack goes at its first tick: none is made.
            if kind.name() == "minecraft:item" && data.get("Item").is_none() {
                let name = Text::translatable("block.minecraft.air");
                return Ok(display_name(kind.name(), self.random_uuid(), name));
            }
            data.insert("id", Tag::String(kind.name().into()));
            data.insert("Pos", Tag::List(position.map(Tag::Double).to_vec()));
            let spare = self.random_uuid();
            let entity = Entity::load(self.last_entity_id + 1, &data, spare);
            let entity = entity.ok_or_else(failed)?;
            self.last_entity_id += 1;
            entity
        };
        if self.entities.store.holds(entity.uuid()) {
            return Err(Text::translatable("commands.summon.failed.uuid"));
        }
        let name = match &entity {
            Entity::Item(item) => item_display_name(item),
            Entity::Orb(orb) => {
                let name = Text::translatable("entity.minecraft.experience_orb");
                display_name(kind.name(), orb.uuid, name)
            }
            Entity::Mob(mob) => display_name(kind.name(), mob.uuid, mob_name(mob)),
            Entity::Falling(block) => {
                let name = block.state.block().name().replace(':', ".");
                let name = Text::translatable("entity.minecraft.falling_block_type")
                    .arg(Text::translatable(format!("block.{name}")));
                display_name(kind.name(), block.uuid, name)
            }
            Entity::Arrow(_) | Entity::Thrown(_) | Entity::Cloud(_) | Entity::Tnt(_) => {
                let key = kind.name().replace(':', ".");
                let name = Text::translatable(format!("entity.{key}"));
                display_name(kind.name(), entity.uuid(), name)
            }
        };
        self.add_entity(entity);
        Ok(name)
    }
}
