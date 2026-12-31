//! A lightning bolt (`LightningBolt`): it stands for two ticks, flashes again up to three times,
//! and each tick it is lit strikes what is around. The client draws and sounds it.

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};
use blazerod_worldgen::random::RandomSource;

use crate::body::Body;
use crate::item_entity::nbt::{FARTHEST, numbers, uuid, words};

/// The ticks a flash lasts, and the fires the first one tries around its spot.
const LIFE: i32 = 2;
const FIRES: u8 = 4;

#[derive(Debug, Clone)]
pub struct Bolt {
    pub id: i32,
    pub uuid: u128,
    /// It has no box and does not move.
    pub(crate) body: Body,
    life: i32,
    /// The flashes left, drawn at its first tick.
    flashes: Option<i32>,
    /// The fires this tick asks for, at its spot and around it.
    pub(crate) lights: Option<u8>,
    /// It strikes what is around at this tick.
    pub(crate) strikes: bool,
    /// Seen and heard only: it harms nothing and lights nothing.
    pub(crate) visual_only: bool,
    pub(crate) removed: bool,
    saved: Option<Box<Compound>>,
}

crate::entities::described::kept!(Bolt, Compound::new);

impl std::ops::Deref for Bolt {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl std::ops::DerefMut for Bolt {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

impl Bolt {
    #[must_use]
    pub fn new(id: i32, uuid: u128, position: [f64; 3]) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(0.0, 0.0, position, [0.0; 3]),
            life: LIFE,
            flashes: None,
            lights: None,
            strikes: false,
            visual_only: false,
            removed: false,
            saved: None,
        }
    }

    pub(crate) fn tick(&mut self, random: &mut impl RandomSource) {
        let flashes = *self
            .flashes
            .get_or_insert_with(|| random.next_int_bounded(3) + 1);
        self.lights = (self.life == LIFE).then_some(FIRES);
        self.life = self.life.saturating_sub(1);
        if self.life < 0 {
            if flashes == 0 {
                self.removed = true;
            } else if self.life < -random.next_int_bounded(10) {
                self.flashes = Some(flashes - 1);
                self.life = 1;
                // Again, at its spot alone.
                self.lights = Some(0);
            }
        }
        self.strikes = self.life >= 0;
    }

    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = self
            .saved
            .as_ref()
            .map_or_else(Compound::new, |saved| (**saved).clone());
        let kind = EntityType::LIGHTNING_BOLT;
        data.insert("id", Tag::String(kind.name().into()));
        data.insert("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        data.insert("UUID", words(self.uuid));
        // Ours: vanilla does not save its bolts.
        if self.visual_only {
            data.insert("visual_only", Tag::Byte(1));
        }
        data
    }

    /// None for what is not a bolt we can hold: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        if name.to_string_lossy() != EntityType::LIGHTNING_BOLT.name() {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut bolt = Self::new(id, own, position);
        bolt.visual_only = matches!(data.get("visual_only"), Some(Tag::Byte(1)));
        bolt.saved = Some(Box::new(data.clone()));
        Some(bolt)
    }
}
