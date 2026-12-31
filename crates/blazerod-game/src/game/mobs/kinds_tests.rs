//! What a kind of creature decides for itself, told apart with a description of a monster
//! which no entity type of the game has: a new kind is a description, and nothing else.

use blazerod_data::{EntityType, SoundEvent};
use blazerod_protocol::play::Clientbound as Packet;
use blazerod_protocol::play::clientbound::Sound;

use super::data;
use crate::entities::Entity;
use crate::game::tests::{advance, game, join};
use crate::game::{Game, Out};
use crate::mob::{Category, Mob, Species, Voice};

static MONSTER: Species = Species {
    kind: EntityType::ZOMBIE,
    name: "entity.minecraft.zombie",
    category: Category::Monster,
    peaceful: false,
    despawns_far: true,
    spawn_rule: None,
    size: [[0.6, 1.95, 1.74], [0.3, 0.975, 0.87]],
    max_health: 20.0,
    speed: 0.25,
    follow_range: 35.0,
    attack_damage: 0.0,
    armor: 0.0,
    variants: None,
    volume: 1.0,
    voices: &[(
        "",
        Voice {
            hurt: SoundEvent::ENTITY_ZOMBIE_HURT,
            death: SoundEvent::ENTITY_ZOMBIE_DEATH,
            ambient: Some(SoundEvent::ENTITY_ZOMBIE_AMBIENT),
            step: Some(SoundEvent::ENTITY_ZOMBIE_STEP),
            eat: None,
        },
    )],
    young_voice: None,
    loot: "minecraft:entities/cow",
    young_flag: false,
    burns_in_day: false,
    spawn: None,
    food: None,
    lure: None,
    lays: None,
    wool: false,
    goals: &[],
};

/// An idle voice this far from due is not heard in the length of a test.
const QUIET: i32 = -10_000;

/// A game with a loaded player, and `species` standing `up` blocks above the ground, `ahead`
/// blocks south of them.
fn facing(species: &'static Species, up: f64, ahead: f64) -> (Game, i32, i32) {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    advance(&mut game);
    game.input(player, crate::game::Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let [x, y, z] = game.players[&player].player.position;
    let mut mob = game.new_mob(species, [x, y + up, z + ahead]);
    mob.no_ai = up == 0.0;
    // It says nothing of its own meanwhile: what is heard is what was done to it.
    mob.ambient_time = QUIET;
    let id = mob.id;
    game.add_entity(Entity::from(mob));
    game.take_out(player);
    (game, player, id)
}

fn only(game: &Game) -> &Mob {
    game.mobs().iter().next().unwrap()
}

fn sounds(game: &mut Game, player: i32) -> Vec<Sound> {
    let out = game.take_out(player);
    let packets = out.iter().filter_map(|out| match out {
        Out::Packet(body) => match Packet::decode(body) {
            Ok(Packet::Sound(sound)) => Some(sound),
            _ => None,
        },
        _ => None,
    });
    packets.collect()
}

/// `SoundSource` and the sound of each.
fn heard(game: &mut Game, player: i32) -> Vec<(i32, String)> {
    let all = sounds(game, player).into_iter();
    all.map(|sound| (sound.source.0, format!("{:?}", sound.sound)))
        .collect()
}

fn sound_of(event: SoundEvent) -> String {
    let mut game = game();
    let player = join(&mut game, 1);
    advance(&mut game);
    game.take_out(player);
    let at = game.players[&player].player.position;
    game.play_sound(None, at, i32::from(event.id()), 0, 1.0, 1.0);
    heard(&mut game, player).remove(0).1
}

#[test]
fn a_monster_is_told_and_saved_with_no_age_and_no_variant() {
    let (game, _, _) = facing(&MONSTER, 0.0, 2.0);
    let mob = only(&game);
    let fields: Vec<u8> = data(mob).iter().map(|field| field.0).collect();
    assert!(fields.iter().all(|&at| at < 16), "{fields:?}");
    let saved = mob.save();
    for key in ["Age", "AgeLocked", "InLove", "ForcedAge", "variant"] {
        assert!(saved.get(key).is_none(), "{key}");
    }
    assert!(saved.get("sound_variant").is_none());
    let attributes = format!("{:?}", saved.get("attributes"));
    let follow = format!("{:?}", blazerod_nbt::Tag::Double(35.0));
    assert!(attributes.contains(&follow), "{attributes}");
}

#[test]
fn a_monster_is_hurt_and_heard_as_a_hostile_one() {
    let (mut game, player, id) = facing(&MONSTER, 0.0, 2.0);
    game.kill_mob(id);
    let death = sound_of(SoundEvent::ENTITY_ZOMBIE_DEATH);
    assert_eq!(heard(&mut game, player), [(5, death)]);
    let (mut game, player, id) = facing(&crate::mob::COW, 0.0, 2.0);
    game.kill_mob(id);
    let heard = heard(&mut game, player);
    assert_eq!(heard.iter().map(|one| one.0).collect::<Vec<_>>(), [6]);
}

/// A monster gives five points and a young one drops what it has: only animals do not.
#[test]
fn a_young_monster_drops_and_gives_five_points_where_a_calf_gives_nothing() {
    let points = |species: &'static Species| {
        let (mut game, _, id) = facing(species, 0.0, 6.0);
        let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
        mob.set_age(-24000);
        mob.hurt_by_player();
        game.kill_mob(id);
        // Two orbs of one may have joined: one which stands for both.
        let orbs = game.orbs().iter().map(|orb| orb.value * orb.count);
        (orbs.sum::<i32>(), game.items().is_empty())
    };
    assert_eq!(points(&MONSTER), (5, false));
    assert_eq!(points(&crate::mob::COW), (0, true));
}

#[test]
fn a_monster_does_not_grow_up() {
    let (mut game, _, id) = facing(&MONSTER, 0.0, 2.0);
    let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
    mob.set_age(-10);
    for _ in 0..20 {
        game.tick();
    }
    assert_eq!(only(&game).age, -10);
}

/// An animal is told how old it is; a monster's age, whatever it says, is not.
#[test]
fn only_an_animal_is_told_its_age() {
    let told = |species: &'static Species| {
        let (mut game, _, id) = facing(species, 0.0, 2.0);
        let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
        mob.set_age(-24000);
        mob.age_locked = true;
        let fields = data(mob).into_iter();
        let ages = fields.filter(|field| field.0 == 16 || field.0 == 17);
        ages.map(|field| field.0).collect::<Vec<_>>()
    };
    assert_eq!(told(&crate::mob::COW), [16, 17]);
    assert_eq!(told(&MONSTER), [0u8; 0]);
}

/// Before any bonus was drawn for it, too.
#[test]
fn a_creature_is_saved_with_the_follow_range_of_its_kind() {
    let saved = Mob::new(&MONSTER, 1, 2, [0.0; 3]).save();
    let attributes = format!("{:?}", saved.get("attributes"));
    let follow = format!("{:?}", blazerod_nbt::Tag::Double(35.0));
    assert!(attributes.contains(&follow), "{attributes}");
}

/// What is heard in the tick it lands: more at once than it says or walks.
fn landing(game: &mut Game, player: i32) -> Vec<(i32, String)> {
    let mut ticks = (0..40).map(|_| {
        game.tick();
        heard(game, player)
    });
    ticks.find(|heard| heard.len() > 1).unwrap_or_default()
}

/// From 10 blocks up: a big fall, then the block landed on, then the voice.
#[test]
fn a_monster_falls_with_its_own_sound() {
    let (mut game, player, _) = facing(&MONSTER, 10.0, 6.0);
    let heard = landing(&mut game, player);
    assert_eq!(heard.len(), 3, "{heard:?}");
    assert!(heard.iter().all(|one| one.0 == 5), "{heard:?}");
    assert_eq!(heard[0].1, sound_of(SoundEvent::ENTITY_HOSTILE_BIG_FALL));
}

/// Each voice of a cow has its own sounds.
#[test]
fn a_moody_cow_complains_with_its_own_voice() {
    let (mut game, player, id) = facing(&crate::mob::COW, 0.0, 2.0);
    let moody = blazerod_data::synced::COW_SOUND_VARIANT
        .registry
        .id("minecraft:moody")
        .unwrap();
    game.entities.store.get_mut::<Mob>(id).unwrap().sound = moody;
    game.kill_mob(id);
    let death = sound_of(SoundEvent::ENTITY_COW_MOODY_DEATH);
    assert_eq!(heard(&mut game, player)[0].1, death);
}

/// What lava does to it is heard as its voice is.
#[test]
fn a_monster_in_lava_is_heard_as_a_hostile_one() {
    let (mut game, player, id) = facing(&MONSTER, 0.0, 2.0);
    let mob = game.entities.store.get_mut::<Mob>(id).unwrap();
    mob.harms.push(crate::mob::harm::Harm::Lava);
    game.harm_mobs();
    let heard = heard(&mut game, player);
    let burn = sound_of(SoundEvent::ENTITY_GENERIC_BURN);
    assert!(heard.iter().any(|one| one.1 == burn), "{heard:?}");
    assert!(heard.iter().all(|one| one.0 == 5), "{heard:?}");
}

#[test]
fn an_animal_falls_with_the_sound_of_any_creature() {
    let (mut game, player, _) = facing(&crate::mob::COW, 10.0, 6.0);
    let heard = landing(&mut game, player);
    assert_eq!(heard[0].1, sound_of(SoundEvent::ENTITY_GENERIC_BIG_FALL));
    assert!(heard.iter().all(|one| one.0 == 6), "{heard:?}");
}

/// What an animal keeps of its love and of its growth is there before either has happened.
#[test]
fn an_animal_is_saved_with_its_love_and_its_forced_age() {
    let saved = Mob::new(&crate::mob::COW, 1, 2, [0.0; 3]).save();
    for key in ["InLove", "ForcedAge"] {
        assert_eq!(
            format!("{:?}", saved.get(key)),
            format!("{:?}", Some(&blazerod_nbt::Tag::Int(0))),
            "{key}"
        );
    }
}

/// Both the look and the voice of one which has another than the default are told.
#[test]
fn a_newcomer_is_told_the_look_and_the_voice() {
    let rank = |registry: &blazerod_data::synced::SyncedRegistry, name| {
        registry.registry.id(name).unwrap()
    };
    let mut mob = Mob::new(&crate::mob::COW, 1, 2, [0.0; 3]);
    mob.variant = rank(&blazerod_data::synced::COW_VARIANT, "minecraft:cold");
    mob.sound = rank(&blazerod_data::synced::COW_SOUND_VARIANT, "minecraft:moody");
    let told: Vec<u8> = data(&mob).iter().map(|field| field.0).collect();
    assert!(told.contains(&18) && told.contains(&19), "{told:?}");
}

/// The sound of an effect is heard as the rest of the creature, and a monster has no range
/// from which food tempts it.
#[test]
fn an_effect_and_the_attributes_of_a_monster_are_those_of_its_kind() {
    let (mut game, player, id) = facing(&MONSTER, 0.0, 2.0);
    let effect = blazerod_data::MobEffect::BAD_OMEN;
    let lasting = crate::effect::Instance::new(100, 0);
    assert!(game.add_mob_effect(id, effect, lasting));
    let heard = heard(&mut game, player);
    assert_eq!(heard.iter().map(|one| one.0).collect::<Vec<_>>(), [5]);
    let mob = only(&game);
    let follow = mob.attribute_range("minecraft:follow_range").unwrap();
    assert_eq!(follow.0, 35.0);
    assert_eq!(mob.attribute_range("minecraft:tempt_range"), None);
    let cow = Mob::new(&crate::mob::COW, 1, 2, [0.0; 3]);
    let tempt = cow.attribute_range("minecraft:tempt_range").unwrap();
    assert_eq!(tempt.0, 10.0);
}
