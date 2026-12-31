//! What a command reads and changes of an entity, of whichever kind it is: a new kind has to
//! be added to [`Entity`] to compile, and every selector then finds it.

use blazerod_data::EntityType;
use blazerod_nbt::Tag;
use blazerod_text::Text;

use super::Entity;

impl Entity {
    /// The full name of its type.
    pub(crate) fn kind_name(&self) -> &'static str {
        match self {
            Self::Item(_) => EntityType::ITEM.name(),
            Self::Orb(_) => EntityType::EXPERIENCE_ORB.name(),
            Self::Mob(mob) => mob.species.kind.name(),
            Self::Arrow(arrow) => arrow.kind.name(),
            Self::Thrown(thrown) => thrown.kind.name(),
            Self::Cloud(_) => EntityType::AREA_EFFECT_CLOUD.name(),
            Self::Falling(_) => EntityType::FALLING_BLOCK.name(),
            Self::Tnt(_) => EntityType::TNT.name(),
            Self::Boat(boat) => boat.kind.name(),
            Self::Bolt(_) => EntityType::LIGHTNING_BOLT.name(),
            Self::Rocket(_) => EntityType::FIREWORK_ROCKET.name(),
            Self::Bobber(_) => EntityType::FISHING_BOBBER.name(),
        }
    }

    /// `getTypeName`: that of a falling block says which block.
    pub(crate) fn type_name(&self) -> Text {
        let key = |id: &str| id.replace(':', ".");
        let kind = Text::translatable(format!("entity.{}", key(self.kind_name())));
        match self {
            Self::Falling(block) => {
                let name = key(block.state.block().name());
                Text::translatable("entity.minecraft.falling_block_type")
                    .arg(Text::translatable(format!("block.{name}")))
            }
            _ => kind,
        }
    }

    /// The pitch and the yaw.
    pub(crate) fn rotation(&self) -> [f32; 2] {
        match self {
            Self::Item(item) => [item.pitch, item.yaw],
            Self::Orb(orb) => [0.0, orb.yaw],
            Self::Mob(mob) => [mob.pitch, mob.yaw],
            Self::Arrow(arrow) => [arrow.pitch, arrow.yaw],
            Self::Thrown(thrown) => [thrown.pitch, thrown.yaw],
            Self::Rocket(rocket) => [rocket.pitch, rocket.yaw],
            Self::Cloud(_) | Self::Falling(_) | Self::Tnt(_) | Self::Bolt(_) => [0.0; 2],
            Self::Bobber(bobber) => [bobber.pitch, bobber.yaw],
            Self::Boat(boat) => [0.0, boat.yaw],
        }
    }

    /// `setYRot` and `setXRot`: an orb and a cloud have no pitch to keep, and a cloud no yaw.
    pub(crate) fn turn(&mut self, turn: impl Fn([f32; 2]) -> [f32; 2]) {
        let [pitch, yaw] = turn(self.rotation());
        match self {
            Self::Item(item) => (item.pitch, item.yaw) = (pitch, yaw),
            Self::Orb(orb) => orb.yaw = yaw,
            Self::Mob(mob) => (mob.pitch, mob.yaw) = (pitch, yaw),
            Self::Arrow(arrow) => (arrow.pitch, arrow.yaw) = (pitch, yaw),
            Self::Thrown(thrown) => (thrown.pitch, thrown.yaw) = (pitch, yaw),
            Self::Rocket(rocket) => (rocket.pitch, rocket.yaw) = (pitch, yaw),
            Self::Cloud(_) | Self::Falling(_) | Self::Tnt(_) | Self::Bolt(_) => {}
            Self::Bobber(bobber) => (bobber.pitch, bobber.yaw) = (pitch, yaw),
            Self::Boat(boat) => boat.yaw = yaw,
        }
    }

    /// `getEyeHeight`: what its type gives, or 0.85 of its height.
    pub(crate) fn eyes(&self) -> f64 {
        let height = self.body().bounds();
        let height = (height.max[1] - height.min[1]) as f32;
        match self {
            Self::Item(_) => 0.2125,
            Self::Mob(mob) => mob.eye_height(),
            Self::Arrow(_) => f64::from(0.13_f32),
            Self::Tnt(_) => f64::from(0.15_f32),
            // `eyeHeight`: its whole height.
            Self::Boat(_) => f64::from(height),
            Self::Orb(_)
            | Self::Thrown(_)
            | Self::Cloud(_)
            | Self::Falling(_)
            | Self::Bolt(_)
            | Self::Bobber(_)
            | Self::Rocket(_) => f64::from(height * 0.85),
        }
    }

    /// What its file keeps under `name`.
    pub(crate) fn tag(&self, name: &str) -> Option<&Tag> {
        match self {
            Self::Item(item) => item.tag(name),
            Self::Orb(orb) => orb.tag(name),
            Self::Mob(mob) => mob.tag(name),
            Self::Arrow(arrow) => arrow.tag(name),
            Self::Thrown(thrown) => thrown.tag(name),
            Self::Rocket(rocket) => rocket.tag(name),
            Self::Cloud(cloud) => cloud.tag(name),
            Self::Falling(block) => block.tag(name),
            Self::Tnt(tnt) => tnt.tag(name),
            Self::Boat(boat) => boat.tag(name),
            Self::Bolt(bolt) => bolt.tag(name),
            Self::Bobber(bobber) => bobber.tag(name),
        }
    }

    /// Puts the list of `Tags` in what will be saved.
    pub(crate) fn set_tags(&mut self, tags: Tag) {
        match self {
            Self::Item(item) => item.set_tags(tags),
            Self::Orb(orb) => orb.set_tags(tags),
            Self::Mob(mob) => mob.set_tags(tags),
            Self::Arrow(arrow) => arrow.set_tags(tags),
            Self::Thrown(thrown) => thrown.set_tags(tags),
            Self::Rocket(rocket) => rocket.set_tags(tags),
            Self::Cloud(cloud) => cloud.set_tags(tags),
            Self::Falling(block) => block.set_tags(tags),
            Self::Tnt(tnt) => tnt.set_tags(tags),
            Self::Boat(boat) => boat.set_tags(tags),
            Self::Bolt(bolt) => bolt.set_tags(tags),
            Self::Bobber(bobber) => bobber.set_tags(tags),
        }
    }
}

/// `tag` and `set_tags` of what keeps its file as it was read, or else starts from `fresh`.
macro_rules! kept {
    ($kind:ty, $fresh:expr) => {
        impl $kind {
            pub(crate) fn tag(&self, name: &str) -> Option<&Tag> {
                self.saved.as_ref()?.get(name)
            }

            pub(crate) fn set_tags(&mut self, tags: Tag) {
                let saved = self.saved.get_or_insert_with(|| Box::new($fresh()));
                crate::player::put_tags(saved, tags);
            }
        }
    };
}
pub(crate) use kept;
