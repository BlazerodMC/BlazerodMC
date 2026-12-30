//! Every kind of entity the world holds, found and changed by the commands.

use blazerod_text::english_message;
use blazerod_world::save::GameType;

use crate::game::Game;
use crate::game::movement::tests::{arrive, world};

/// What `/summon` can make of each variant of `Entity`, and the name each is shown by.
const KINDS: [(&str, &str); 15] = [
    // First: it is gone after two ticks, and a kill takes one.
    ("lightning_bolt", "Lightning Bolt"),
    ("item", "Stone"),
    ("experience_orb", "Experience Orb"),
    ("cow", "Cow"),
    ("arrow", "Arrow"),
    ("spectral_arrow", "Spectral Arrow"),
    ("trident", "Trident"),
    ("snowball", "Snowball"),
    ("egg", "Thrown Egg"),
    ("ender_pearl", "Thrown Ender Pearl"),
    ("experience_bottle", "Thrown Bottle o' Enchanting"),
    ("splash_potion", "Splash Potion"),
    ("lingering_potion", "Lingering Potion"),
    ("area_effect_cloud", "Area Effect Cloud"),
    ("falling_block", "Falling Sand"),
];

fn run(game: &mut Game, line: &str) -> Vec<String> {
    game.run_console(line, false).lines
}

/// A UUID as a command writes it.
fn hyphened(uuid: u128) -> String {
    let hex = format!("{uuid:032x}");
    let [a, b, c, d, e] = [0..8, 8..12, 12..16, 16..20, 20..32].map(|at| &hex[at]);
    format!("{a}-{b}-{c}-{d}-{e}")
}

fn told(key: &str, args: &[&str]) -> Vec<String> {
    vec![format!("System chat: {}", english_message(key, args))]
}

/// One of each, one block apart going east from x 2.5, in the order of the list.
fn all() -> Game {
    let (mut game, _) = world(GameType::Creative, &[]);
    for (x, (kind, _)) in (2..).zip(KINDS) {
        let data = match kind {
            "item" => " {Item:{id:\"minecraft:stone\",count:1}}",
            // It hangs for the moment the tests look at it.
            "falling_block" => " {BlockState:{Name:\"minecraft:sand\"}}",
            _ => "",
        };
        run(&mut game, &format!("summon {kind} {x}.5 -50 0.5{data}"));
    }
    game
}

/// How many `selector` names, as `tag add` counts them.
fn count(game: &mut Game, selector: &str) -> usize {
    let said = run(game, &format!("tag {selector} add counted"));
    run(game, &format!("tag {selector} remove counted"));
    let many = |n: usize| {
        told(
            "commands.tag.add.success.multiple",
            &["counted", &n.to_string()],
        )
    };
    let one = said.first().is_some_and(|line| line.contains("to "));
    (0..=20)
        .find(|&n| said == many(n))
        .unwrap_or(usize::from(one))
}

#[test]
fn every_kind_is_found_by_its_type_name_tag_and_distance() {
    let mut game = all();
    assert_eq!(count(&mut game, "@e[type=!player]"), KINDS.len());
    for (x, (kind, name)) in (2..).zip(KINDS) {
        let uuid = hyphened(of(&mut game, kind).uuid());
        assert_eq!(count(&mut game, &uuid), 1, "{kind}");
        let typed = format!("@e[type={kind}]");
        assert_eq!(count(&mut game, &typed), 1, "{typed}");
        let named = format!("@e[name=\"{name}\"]");
        assert_eq!(count(&mut game, &named), 1, "{named}");
        let near = format!("@e[x={x}.5,y=-50,z=0.5,distance=..0.4]");
        assert_eq!(count(&mut game, &near), 1, "{near}");
        let added = run(&mut game, &format!("tag {typed} add mine"));
        let wanted = told("commands.tag.add.success.single", &["mine", name]);
        assert_eq!(added, wanted, "{kind}");
        assert_eq!(count(&mut game, "@e[tag=mine]"), 1, "{kind}");
        // Its file keeps the tag beside the rest of what it says of itself.
        let entity = game
            .entities
            .store
            .entities()
            .find(|e| e.tag("Tags").is_some());
        let saved = entity.map(crate::entities::Entity::save).expect(kind);
        assert!(
            saved.get("Tags").is_some() && saved.get("Pos").is_some(),
            "{kind}"
        );
        run(&mut game, "tag @e remove mine");
    }
}

#[test]
fn every_kind_is_teleported_turned_and_killed() {
    let mut game = all();
    for (kind, name) in KINDS {
        let selector = format!("@e[type={kind},limit=1]");
        run(&mut game, &format!("tp {selector} 0.5 -40 8.5 30 20"));
        let found = count(&mut game, "@e[x=0.5,y=-40,z=8.5,distance=..0.1]");
        assert_eq!(found, 1, "{kind}");
        let entity = game
            .entities
            .store
            .entities()
            .find(|e| e.body().position[1] == -40.0);
        let turned = entity.expect(kind).rotation();
        let wanted = match kind {
            "area_effect_cloud" | "falling_block" | "lightning_bolt" => [0.0, 0.0],
            "experience_orb" => [0.0, 30.0],
            _ => [20.0, 30.0],
        };
        assert_eq!(turned, wanted, "{kind}");
        let killed = run(&mut game, &format!("kill {selector}"));
        let wanted = told("commands.kill.success.single", &[name]);
        assert_eq!(killed, wanted, "{kind}");
        // What a creature drops flies, and could come back past the spot of a later kind.
        if kind == "cow" {
            run(&mut game, "kill @e[type=item]");
        }
        game.tick();
    }
    // A creature lies dead for a while and drops its loot; everything else is gone at once.
    assert_eq!(count(&mut game, "@e[type=!player,type=!cow,type=!item]"), 0);
}

#[test]
fn the_arbitrary_order_is_that_in_which_they_came() {
    let mut game = all();
    for limit in 1..=KINDS.len() {
        run(
            &mut game,
            &format!("tag @e[type=!player,limit={limit}] add first"),
        );
        assert_eq!(count(&mut game, "@e[tag=first]"), limit);
        let (kind, _) = KINDS[limit - 1];
        assert_eq!(count(&mut game, &format!("@e[type={kind},tag=first]")), 1);
    }
}

#[test]
fn what_is_no_creature_is_refused_as_by_vanilla() {
    let mut game = all();
    for (line, key, args) in [
        (
            "effect give @e[type=arrow] speed",
            "commands.effect.give.failed.single",
            &["1", "Arrow"][..],
        ),
        (
            "enchant @e[type=arrow] sharpness",
            "commands.enchant.failed.entity",
            &["Arrow"],
        ),
        (
            "attribute @e[type=arrow,limit=1] scale get",
            "commands.attribute.failed.entity",
            &["Arrow"],
        ),
        (
            "damage @e[type=arrow,limit=1] 1",
            "commands.damage.invulnerable",
            &[],
        ),
    ] {
        assert_eq!(run(&mut game, line), told(key, args), "{line}");
    }
}

/// The entity of `kind`, as the store holds it.
fn of<'a>(game: &'a mut Game, kind: &str) -> &'a mut crate::entities::Entity {
    let store = &mut game.entities.store;
    let id = store
        .entities()
        .find(|e| e.kind_name() == format!("minecraft:{kind}"))
        .map(crate::entities::Entity::id)
        .expect(kind);
    &mut store.entry_mut(store.index(id).unwrap()).entity
}

#[test]
fn players_stand_among_the_entities_in_the_order_they_came() {
    let (mut game, _) = world(GameType::Creative, &[]);
    arrive(&mut game, GameType::Creative, 2);
    run(&mut game, "summon arrow 2.5 -50 0.5");
    arrive(&mut game, GameType::Creative, 3);
    // Two players, the arrow, then a third one.
    for (limit, players, arrows) in [(1, 1, 0), (2, 2, 0), (3, 2, 1), (4, 3, 1)] {
        run(&mut game, &format!("tag @e[limit={limit}] add first"));
        assert_eq!(count(&mut game, "@a[tag=first]"), players, "{limit}");
        assert_eq!(
            count(&mut game, "@e[type=arrow,tag=first]"),
            arrows,
            "{limit}"
        );
        run(&mut game, "tag @e remove first");
    }
}

#[test]
fn a_uuid_names_an_entity_until_it_is_gone() {
    let mut game = all();
    let uuid = hyphened(of(&mut game, "arrow").uuid());
    let killed = run(&mut game, &format!("tag {uuid} add mine"));
    let wanted = told("commands.tag.add.success.single", &["mine", "Arrow"]);
    assert_eq!(killed, wanted);
    of(&mut game, "arrow").remove();
    // Not yet swept away, and no longer of the level.
    assert_eq!(count(&mut game, &uuid), 0);
    assert_eq!(count(&mut game, "@e[type=arrow]"), 0);
}

#[test]
fn the_name_of_its_own_is_that_of_any_kind() {
    let (mut game, _) = world(GameType::Creative, &[]);
    run(&mut game, "summon arrow 2.5 -50 0.5 {CustomName:\"Bob\"}");
    assert_eq!(count(&mut game, "@e[name=Bob]"), 1);
    assert_eq!(count(&mut game, "@e[name=Arrow]"), 0);
    let killed = run(&mut game, "kill @e[type=arrow]");
    assert_eq!(killed, told("commands.kill.success.single", &["Bob"]));
}

#[test]
fn the_eyes_are_those_of_the_type() {
    let mut game = all();
    // Snowballs are a quarter of a block high, orbs and clouds half.
    for (kind, eyes) in [
        ("item", 0.2125),
        ("arrow", 0.13),
        ("trident", 0.13),
        ("snowball", 0.2125),
        ("experience_orb", 0.425),
        ("area_effect_cloud", 0.425),
    ] {
        let found = of(&mut game, kind).eyes();
        assert!((found - eyes).abs() < 1e-6, "{kind} {found}");
    }
}
