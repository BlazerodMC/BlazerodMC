//! An arrow as the entity files hold it (`Entity.saveWithoutId` and `load`, then
//! `Projectile` and `AbstractArrow`, `addAdditionalSaveData` and `readAdditionalSaveData`).

use blazerod_data::{Block, BlockState, EntityType, Item};
use blazerod_nbt::{Compound, Tag};

use super::{Arrow, BASE_DAMAGE, GLOW, Pickup};
use crate::inventory::{Slot, Stack, read_slot};
use crate::item_entity::nbt::{FARTHEST, motion, numbers, rotation, uuid, words};

/// `BlockState.CODEC`: the name of the block for its default state.
pub(crate) fn state_tag(state: BlockState) -> Tag {
    let name = Tag::String(state.block().name().into());
    if state == state.block().default_state() {
        return name;
    }
    let mut properties = Compound::new();
    for (key, value) in state.properties() {
        properties.insert(key, Tag::String(value.into()));
    }
    let mut entry = Compound::new();
    entry.insert("id", name);
    entry.insert("properties", Tag::Compound(properties));
    Tag::Compound(entry)
}

pub(crate) fn state_of(tag: &Tag) -> Option<BlockState> {
    let (name, properties) = match tag {
        Tag::Compound(entry) => (entry.get("id")?, entry.get("properties")),
        name => (name, None),
    };
    let Tag::String(name) = name else {
        return None;
    };
    let name = name.to_string_lossy();
    // A name without a namespace is vanilla's.
    let block = Block::from_name(&name).or_else(|| Block::from_name(&format!("minecraft:{name}")));
    let mut state = block?.default_state();
    if let Some(Tag::Compound(properties)) = properties {
        for (key, value) in properties.iter() {
            if let Tag::String(value) = value {
                let (key, value) = (key.to_string_lossy(), value.to_string_lossy());
                state = state.with_property(&key, &value).unwrap_or(state);
            }
        }
    }
    Some(state)
}

fn stack_of(tag: Option<&Tag>) -> Option<Stack> {
    match read_slot(tag?) {
        Slot::Stack(stack) if stack.count > 0 => Some(stack),
        _ => None,
    }
}

crate::entities::described::kept!(Arrow, fresh);

impl Arrow {
    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = match &self.saved {
            Some(saved) => (**saved).clone(),
            None => fresh(),
        };
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("id", Tag::String(self.kind.name().into()));
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("Motion", Tag::List(self.velocity.map(Tag::Double).to_vec()));
        put(
            "Rotation",
            Tag::List(vec![Tag::Float(self.yaw), Tag::Float(self.pitch)]),
        );
        put("UUID", words(self.uuid));
        put("OnGround", Tag::Byte(self.on_ground.into()));
        if let Some(owner) = self.owner {
            put("Owner", words(owner));
        }
        put("LeftOwner", Tag::Byte(self.left_owner.into()));
        let fire = self.fire.clamp(0, i16::MAX.into()) as i16;
        put("Fire", Tag::Short(fire));
        put("PierceLevel", Tag::Byte(self.pierce as i8));
        put("HasBeenShot", Tag::Byte((self.ticks > 0).into()));
        put("life", Tag::Short(self.life as i16));
        if let Some(struck) = self.struck {
            put("inBlockState", state_tag(struck));
        }
        put("shake", Tag::Byte(self.shake as i8));
        put("inGround", Tag::Byte(self.in_ground.into()));
        put("pickup", Tag::Byte(self.pickup as i8));
        put("damage", Tag::Double(self.base_damage));
        put("crit", Tag::Byte(self.critical.into()));
        put("item", Tag::Compound(self.stack.entry()));
        if self.kind == EntityType::SPECTRAL_ARROW {
            put("Duration", Tag::Int(self.glow));
        }
        if self.kind == EntityType::TRIDENT {
            put("DealtDamage", Tag::Byte(self.dealt.into()));
        }
        if self.crossbow {
            put("SoundEvent", Tag::String(CROSSBOW_HIT.into()));
        }
        if let Some(weapon) = &self.weapon {
            put("weapon", Tag::Compound(weapon.entry()));
        }
        data
    }

    /// None for what is not an arrow we can hold: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        let name = name.to_string_lossy();
        let kinds = [
            (EntityType::ARROW, Item::ARROW),
            (EntityType::SPECTRAL_ARROW, Item::SPECTRAL_ARROW),
            (EntityType::TRIDENT, Item::TRIDENT),
        ];
        let (kind, default) = kinds.into_iter().find(|(kind, _)| kind.name() == name)?;
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let stack = stack_of(data.get("item")).unwrap_or_else(|| Stack::plain(default, 1));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut arrow = Self::new(id, own, position, stack);
        arrow.kind = kind;
        arrow.dealt = data.get("DealtDamage").and_then(Tag::as_int).unwrap_or(0) != 0;
        arrow.glow = data.get("Duration").and_then(Tag::as_int).unwrap_or(GLOW);
        arrow.velocity = motion(data.get("Motion"));
        [arrow.yaw, arrow.pitch] = rotation(data.get("Rotation"));
        let number = |key| data.get(key).and_then(Tag::as_int);
        arrow.on_ground = number("OnGround").unwrap_or(0) != 0;
        arrow.owner = uuid(data.get("Owner"));
        // Not to be taken for a new one: its first tick is behind it.
        arrow.ticks = u32::from(number("HasBeenShot").unwrap_or(0) != 0);
        arrow.left_owner = number("LeftOwner").unwrap_or(0) != 0;
        arrow.life = i32::from(number("life").unwrap_or(0) as i16);
        arrow.struck = data.get("inBlockState").and_then(state_of);
        arrow.shake = i32::from(number("shake").unwrap_or(0) as u8);
        arrow.in_ground = number("inGround").unwrap_or(0) != 0;
        // `byOrdinal`, of the byte.
        arrow.pickup = match number("pickup").unwrap_or(0) as i8 {
            1 => Pickup::Allowed,
            2 => Pickup::CreativeOnly,
            _ => Pickup::Disallowed,
        };
        let damage = data.get("damage").and_then(Tag::as_double);
        arrow.base_damage = damage.unwrap_or(BASE_DAMAGE);
        arrow.critical = number("crit").unwrap_or(0) != 0;
        arrow.weapon = stack_of(data.get("weapon"));
        arrow.fire = i32::from(number("Fire").unwrap_or(0) as i16).max(0);
        // A byte in vanilla, whose negative values pierce nothing.
        arrow.pierce = (number("PierceLevel").unwrap_or(0) as i8).max(0) as u8;
        arrow.crossbow = data
            .get("SoundEvent")
            .and_then(crate::player::identifier)
            .is_some_and(|sound| sound.as_str() == CROSSBOW_HIT);
        arrow.needs_sync = true;
        arrow.saved = Some(Box::new(data.clone()));
        Some(arrow)
    }
}

const CROSSBOW_HIT: &str = "minecraft:item.crossbow.hit";

/// What vanilla writes for an arrow that nothing has touched, besides what `save` puts.
fn fresh() -> Compound {
    let mut data = Compound::new();
    data.insert("Air", Tag::Short(300));
    data.insert("Fire", Tag::Short(0));
    data.insert("Invulnerable", Tag::Byte(0));
    data.insert("PortalCooldown", Tag::Int(0));
    data.insert("fall_distance", Tag::Double(0.0));
    data.insert("PierceLevel", Tag::Byte(0));
    data.insert(
        "SoundEvent",
        Tag::String("minecraft:entity.arrow.hit".into()),
    );
    data
}
