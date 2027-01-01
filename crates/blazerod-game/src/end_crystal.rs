//! An end crystal (`EndCrystal`): it hangs still, may show no bottom and may point a beam at a
//! block. Any blow ends it.

use std::ops::{Deref, DerefMut};

use blazerod_data::EntityType;
use blazerod_nbt::{Compound, Tag};

use crate::body::Body;
use crate::item_entity::nbt::{FARTHEST, numbers, rotation, uuid, words};

/// `sized(2.0F, 2.0F)`.
const SIZE: f64 = 2.0;

#[derive(Debug, Clone)]
pub struct EndCrystal {
    pub id: i32,
    pub uuid: u128,
    pub(crate) body: Body,
    pub(crate) yaw: f32,
    pub(crate) pitch: f32,
    /// `ShowBottom`: those which are placed show none, those of the spikes do.
    pub show_bottom: bool,
    /// `beam_target`, which the dragon's fight sets to raise it again.
    pub beam_target: Option<[i32; 3]>,
    pub(crate) needs_sync: bool,
    pub(crate) dirty: bool,
    pub(crate) removed: bool,
    /// The saved entity it was read from: what we do not know of is written back.
    saved: Option<Box<Compound>>,
}

impl Deref for EndCrystal {
    type Target = Body;

    fn deref(&self) -> &Body {
        &self.body
    }
}

impl DerefMut for EndCrystal {
    fn deref_mut(&mut self) -> &mut Body {
        &mut self.body
    }
}

/// What vanilla writes for an entity which nothing has touched, besides what `save` puts.
fn fresh() -> Compound {
    let mut data = Compound::new();
    data.insert("Air", Tag::Short(300));
    data.insert("Fire", Tag::Short(0));
    data.insert("Invulnerable", Tag::Byte(0));
    data.insert("PortalCooldown", Tag::Int(0));
    data.insert("fall_distance", Tag::Double(0.0));
    data
}

crate::entities::described::kept!(EndCrystal, fresh);

impl EndCrystal {
    /// One at `position`, as the world's features and a command make it: its bottom shown.
    pub(crate) fn new(id: i32, uuid: u128, position: [f64; 3]) -> Self {
        Self {
            id,
            uuid,
            body: Body::new(SIZE, SIZE, position, [0.0; 3]),
            yaw: 0.0,
            pitch: 0.0,
            show_bottom: true,
            beam_target: None,
            needs_sync: false,
            dirty: false,
            removed: false,
            saved: None,
        }
    }

    /// `Invulnerable`: only one who may harm anything ends it.
    pub(crate) fn invulnerable(&self) -> bool {
        let tag = self
            .saved
            .as_ref()
            .and_then(|data| data.get("Invulnerable"));
        tag.and_then(Tag::as_int).unwrap_or(0) != 0
    }

    /// The entry of the entity list of its chunk.
    pub(crate) fn save(&self) -> Compound {
        let mut data = match &self.saved {
            Some(saved) => (**saved).clone(),
            None => fresh(),
        };
        let mut put = |key: &str, tag| {
            data.insert(key, tag);
        };
        put("id", Tag::String(EntityType::END_CRYSTAL.name().into()));
        put("Pos", Tag::List(self.position.map(Tag::Double).to_vec()));
        put("Motion", Tag::List(self.velocity.map(Tag::Double).to_vec()));
        put(
            "Rotation",
            Tag::List(vec![Tag::Float(self.yaw), Tag::Float(self.pitch)]),
        );
        put("UUID", words(self.uuid));
        put("OnGround", Tag::Byte(self.on_ground.into()));
        put("ShowBottom", Tag::Byte(self.show_bottom.into()));
        match self.beam_target {
            Some(at) => put("beam_target", Tag::IntArray(at.to_vec())),
            None => {
                data = crate::block_data::without(&data, &["beam_target"]);
            }
        }
        data
    }

    /// None for what is not an end crystal: the caller keeps it as it is.
    pub(crate) fn load(id: i32, data: &Compound, new_uuid: u128) -> Option<Self> {
        let Some(Tag::String(name)) = data.get("id") else {
            return None;
        };
        if name.to_string_lossy() != EntityType::END_CRYSTAL.name() {
            return None;
        }
        let position: [f64; 3] = numbers(data.get("Pos"))?;
        if !position.iter().all(|n| n.is_finite()) {
            return None;
        }
        let position = std::array::from_fn(|a| position[a].clamp(-FARTHEST[a], FARTHEST[a]));
        let own = uuid(data.get("UUID")).unwrap_or(new_uuid);
        let mut crystal = Self::new(id, own, position);
        [crystal.yaw, crystal.pitch] = rotation(data.get("Rotation"));
        let shows = data.get("ShowBottom").and_then(Tag::as_int);
        crystal.show_bottom = shows.unwrap_or(1) != 0;
        if let Some(Tag::IntArray(at)) = data.get("beam_target") {
            crystal.beam_target = <[i32; 3]>::try_from(at.as_slice()).ok();
        }
        crystal.needs_sync = true;
        crystal.saved = Some(Box::new(data.clone()));
        Some(crystal)
    }
}
