use blazerod_data::synced::WORLDGEN_BIOME;
use blazerod_data::{Block, Item, SoundEvent};
use blazerod_nbt::Tag;
use blazerod_world::save::GameType;
use blazerod_worldgen::random::{LegacyRandom, RandomSource};

use super::*;
use crate::game::Input;
use crate::game::mobs::tests::{only, ready, received, run};
use crate::mob::{COW, SHEEP, drawn_color};

/// A player on the ground with `count` of `item` in hand, and a sheep two blocks away.
fn sheep(data: &str, item: Item, count: i32) -> (Game, i32, i32) {
    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let [x, y, z] = game.players[&player].player.position;
    run(
        &mut game,
        &format!("summon sheep {x} {y} {} {data}", z + 2.0),
    );
    give(&mut game, player, item, count);
    game.take_out(player);
    let sheep = only(&game).id;
    (game, player, sheep)
}

fn give(game: &mut Game, player: i32, item: Item, count: i32) {
    let playing = game.players.get_mut(&player).unwrap();
    let slot = playing.hand_slot(false);
    playing.player.inventory_mut().slots[slot] = Slot::Stack(Stack::plain(item, count));
    playing.player.game_mode = GameType::Survival;
    playing.player.abilities.instabuild = false;
}

fn held(game: &Game, player: i32) -> Option<Stack> {
    let playing = &game.players[&player];
    match &playing.player.inventory().slots[playing.hand_slot(false)] {
        Slot::Stack(stack) => Some(stack.clone()),
        _ => None,
    }
}

fn click(game: &mut Game, player: i32, target: i32) {
    let offhand = false;
    game.input(
        player,
        Input::Interact {
            target,
            offhand,
            location: [0.0; 3],
        },
    )
    .unwrap();
}

/// What lies on the ground: the item and the count of each stack.
fn lying(game: &Game) -> Vec<(Item, i32)> {
    let items = game.items();
    let stacks = items
        .iter()
        .map(|one| (one.stack.kind.item, one.stack.count));
    stacks.collect()
}

fn sheep_of(game: &mut Game, id: i32) -> &mut Mob {
    game.entities.store.get_mut::<Mob>(id).unwrap()
}

fn sound(event: SoundEvent) -> String {
    format!("Registered({})", event.id())
}

/// A sound which goes with the entity `id`, as the packet reads.
fn sound_of(event: SoundEvent, id: i32) -> String {
    format!(
        "SoundEntity(SoundEntity {{ sound: {}, source: VarInt(7), entity_id: VarInt({id}),",
        sound(event)
    )
}

#[test]
fn shears_take_the_wool_of_a_grown_sheep_once() {
    let (mut game, player, id) = sheep("{NoAI:1b,Color:14b}", Item::SHEARS, 1);
    click(&mut game, player, id);
    let wool = lying(&game);
    assert!((1..=3).contains(&wool.len()), "{wool:?}");
    assert!(
        wool.iter().all(|&one| one == (Item::RED_WOOL, 1)),
        "{wool:?}"
    );
    let [x, y, z] = only(&game).position;
    for item in game.items().iter() {
        // One block up, and thrown a little.
        assert_eq!(item.body.position, [x, y + 1.0, z]);
        assert_eq!(item.pickup_delay, 10);
        let [east, up, south] = item.body.velocity;
        assert!(east.abs() < 0.2 && south.abs() < 0.2 && (0.2..0.3).contains(&up));
    }
    assert!(only(&game).shorn());
    let tool = held(&game, player).unwrap();
    assert_eq!(tool.patch("damage"), Some(Some(&Tag::Int(1))));
    game.tick();
    let packets = received(&mut game, player).join("\n");
    for wanted in [
        &sound_of(SoundEvent::ENTITY_SHEEP_SHEAR, id),
        "SwingAnimation",
        "Byte(30)",
    ] {
        assert!(packets.contains(wanted), "{wanted}: {packets}");
    }
    // Shorn, it gives no more.
    let before = lying(&game);
    click(&mut game, player, id);
    assert_eq!(lying(&game).len(), before.len());
}

#[test]
fn a_lamb_a_cow_and_creative_shears_keep_what_they_have() {
    let (mut game, player, id) = sheep("{NoAI:1b,Age:-24000}", Item::SHEARS, 1);
    click(&mut game, player, id);
    assert!(lying(&game).is_empty() && !only(&game).shorn());
    assert_eq!(held(&game, player).unwrap().patch("damage"), None);

    let (mut game, player, id) = sheep("{NoAI:1b}", Item::SHEARS, 1);
    game.players
        .get_mut(&player)
        .unwrap()
        .player
        .abilities
        .instabuild = true;
    click(&mut game, player, id);
    assert!(only(&game).shorn());
    assert_eq!(held(&game, player).unwrap().patch("damage"), None);

    let (mut game, player) = ready();
    game.input(player, Input::Loaded).unwrap();
    for _ in 0..20 {
        game.tick();
    }
    let at = game.players[&player].player.position;
    let cow = game.new_mob(&COW, at);
    let id = cow.id;
    game.add_entity(cow);
    give(&mut game, player, Item::SHEARS, 1);
    click(&mut game, player, id);
    assert!(lying(&game).is_empty() && !only(&game).shorn());
}

#[test]
fn a_dye_of_another_color_is_put_on_and_used() {
    let (mut game, player, id) = sheep("{NoAI:1b}", Item::RED_DYE, 2);
    received(&mut game, player);
    click(&mut game, player, id);
    assert_eq!(only(&game).color(), 14);
    assert_eq!(held(&game, player).unwrap().count, 1);
    let data = crate::game::mobs::data(only(&game));
    let wool = data.iter().find(|field| field.0 == 18).unwrap();
    assert_eq!(format!("{:?}", wool.1), "Byte(14)");
    let packets = received(&mut game, player).join("\n");
    // The dyer's own client plays the sound.
    assert!(
        !packets.contains(&sound(SoundEvent::ITEM_DYE_USE)),
        "{packets}"
    );
    assert!(!packets.contains("SwingAnimation"), "{packets}");
    assert!(packets.contains("ContainerSetSlot"), "{packets}");
    // The same colour again takes nothing.
    click(&mut game, player, id);
    assert_eq!(held(&game, player).unwrap().count, 1);
    // The last leaves the hand empty, creative keeps it.
    give(&mut game, player, Item::BLUE_DYE, 1);
    click(&mut game, player, id);
    assert_eq!((only(&game).color(), held(&game, player)), (11, None));
    give(&mut game, player, Item::LIME_DYE, 1);
    game.players
        .get_mut(&player)
        .unwrap()
        .player
        .abilities
        .instabuild = true;
    click(&mut game, player, id);
    assert_eq!(only(&game).color(), 5);
    assert_eq!(held(&game, player).unwrap().count, 1);
}

#[test]
fn a_shorn_sheep_takes_no_dye() {
    let (mut game, player, id) = sheep("{NoAI:1b,Sheared:1b}", Item::RED_DYE, 2);
    click(&mut game, player, id);
    assert_eq!(only(&game).color(), 0);
    assert_eq!(held(&game, player).unwrap().count, 2);
}

/// The dye is heard by the others around.
#[test]
fn another_player_hears_the_dye() {
    let (mut game, player, id) = sheep("{NoAI:1b}", Item::RED_DYE, 2);
    let other = crate::game::tests::join(&mut game, 2);
    crate::game::tests::advance(&mut game);
    crate::game::tests::advance(&mut game);
    game.input(other, Input::Loaded).unwrap();
    game.take_out(other);
    click(&mut game, player, id);
    let packets = received(&mut game, other).join("\n");
    assert!(
        packets.contains(&sound_of(SoundEvent::ITEM_DYE_USE, id)),
        "{packets}"
    );
}

#[test]
fn a_killed_sheep_drops_its_mutton_and_the_wool_it_has() {
    for (data, wool) in [
        ("{Color:14b}", Some(Item::RED_WOOL)),
        ("{}", Some(Item::WHITE_WOOL)),
        ("{Color:14b,Sheared:1b}", None),
    ] {
        let (mut game, _, _) = sheep(data, Item::STICK, 1);
        run(&mut game, "kill @e[type=sheep]");
        let left = lying(&game);
        let mutton = left.iter().find(|one| one.0 == Item::MUTTON);
        assert!(
            mutton.is_some_and(|one| (1..=2).contains(&one.1)),
            "{left:?}"
        );
        let others: Vec<_> = left.iter().filter(|one| one.0 != Item::MUTTON).collect();
        match wool {
            Some(wool) => assert_eq!(others, [&(wool, 1)], "{data}"),
            None => assert!(others.is_empty(), "{left:?}"),
        }
    }
}

/// A shorn sheep over `under`, with `here` in its cell, after a bite.
fn bitten(here: Block, under: Block, data: &str, griefing: bool) -> (Game, [i32; 3]) {
    let (mut game, player, id) = sheep(data, Item::STICK, 1);
    run(&mut game, &format!("gamerule mob_griefing {griefing}"));
    let [x, y, z] = only(&game).position.map(|c| c.floor() as i32);
    game.chunks
        .change_block([x, y - 1, z], under.default_state(), 0);
    game.chunks.change_block([x, y, z], here.default_state(), 0);
    received(&mut game, player);
    sheep_of(&mut game, id).graze = Some(Graze::Bite);
    game.graze_mobs();
    (game, [x, y, z])
}

fn blocks(game: &Game, [x, y, z]: [i32; 3]) -> [Block; 2] {
    [y, y - 1].map(|y| game.chunks.block_state(x, y, z).unwrap().block())
}

#[test]
fn a_bite_takes_the_plant_or_the_grass_and_brings_the_wool_back() {
    let (air, dirt, stone) = (Block::AIR, Block::DIRT, Block::STONE);
    let (grass, poppy) = (Block::GRASS_BLOCK, Block::POPPY);
    let shorn = "{NoAI:1b,Sheared:1b}";
    for (here, under, left) in [
        (Block::SHORT_GRASS, grass, [air, grass]),
        (Block::FERN, stone, [air, stone]),
        (air, grass, [air, dirt]),
    ] {
        let (mut game, at) = bitten(here, under, shorn, true);
        assert_eq!(blocks(&game, at), left, "{here:?}");
        assert!(!only(&game).shorn(), "{here:?}");
        game.tick();
        // Without `mob_griefing` the world stays as it was, and it has eaten all the same.
        let (game, at) = bitten(here, under, shorn, false);
        assert_eq!(blocks(&game, at), [here, under], "{here:?}");
        assert!(!only(&game).shorn(), "{here:?}");
    }
    // Neither a plant it eats nor grass under it: nothing.
    let (game, at) = bitten(poppy, stone, shorn, true);
    assert_eq!(blocks(&game, at), [poppy, stone]);
    assert!(only(&game).shorn());
}

#[test]
fn a_bite_is_shown_as_particles_and_the_head_goes_down() {
    let (mut game, player, id) = sheep("{NoAI:1b}", Item::STICK, 1);
    let [x, y, z] = only(&game).position.map(|c| c.floor() as i32);
    let grass = Block::SHORT_GRASS.default_state();
    game.chunks.change_block([x, y, z], grass, 0);
    received(&mut game, player);
    sheep_of(&mut game, id).graze = Some(Graze::Started);
    game.graze_mobs();
    let packets = received(&mut game, player).join("\n");
    assert!(packets.contains("event: 10"), "{packets}");
    assert_eq!(only(&game).graze, None);
    sheep_of(&mut game, id).graze = Some(Graze::Bite);
    game.graze_mobs();
    game.tick();
    let packets = received(&mut game, player).join("\n");
    assert!(packets.contains("event: 2001"), "{packets}");
}

#[test]
fn a_young_one_grows_by_a_minute_for_a_bite() {
    let age = |data: &str| {
        let (game, _) = bitten(Block::SHORT_GRASS, Block::STONE, data, true);
        only(&game).age
    };
    assert_eq!(age("{NoAI:1b,Age:-24000}"), -22_800);
    assert_eq!(age("{NoAI:1b,Age:-600}"), 0);
    assert_eq!(age("{NoAI:1b,Age:-24000,AgeLocked:1b}"), -24_000);
    assert_eq!(age("{NoAI:1b}"), 0);
}

#[test]
fn color_and_shearing_are_saved_and_read() {
    let (mut game, _, _) = sheep("{NoAI:1b,Color:12b,Sheared:1b}", Item::STICK, 1);
    let saved = only(&game).save();
    assert_eq!(saved.get("Color").and_then(Tag::as_int), Some(12));
    assert_eq!(saved.get("Sheared").and_then(Tag::as_int), Some(1));
    run(&mut game, "kill @e[type=sheep]");
    for (data, color) in [("{Color:17b}", 0), ("{Color:-1b}", 0), ("{Color:15b}", 15)] {
        let (game, _, _) = sheep(data, Item::STICK, 1);
        assert_eq!((only(&game).color(), only(&game).shorn()), (color, false));
    }
}

/// What is saved is what it has now, not what it was made with.
#[test]
fn a_color_and_a_shearing_given_later_are_saved() {
    let (mut game, _, id) = sheep("{NoAI:1b}", Item::STICK, 1);
    let mob = sheep_of(&mut game, id);
    mob.set_color(9);
    mob.set_shorn(true);
    let saved = mob.save();
    assert_eq!(saved.get("Color").and_then(Tag::as_int), Some(9));
    assert_eq!(saved.get("Sheared").and_then(Tag::as_int), Some(1));
}

/// What the tick of a sheep asks is done by the tick of the game.
#[test]
fn the_tick_of_the_game_does_what_a_sheep_asks_about_grass() {
    let (mut game, _, id) = sheep("{NoAI:1b,Sheared:1b}", Item::STICK, 1);
    let [x, y, z] = only(&game).position.map(|c| c.floor() as i32);
    let grass = Block::SHORT_GRASS.default_state();
    game.chunks.change_block([x, y, z], grass, 0);
    sheep_of(&mut game, id).graze = Some(Graze::Bite);
    game.tick();
    let here = game.chunks.block_state(x, y, z).unwrap().block();
    assert_eq!((here, only(&game).shorn()), (Block::AIR, false));
}

/// The wool is drawn from the sequence of `shearing/sheep`, whatever the colour.
#[test]
fn the_wool_of_a_shearing_is_drawn_from_the_sequence_of_all_sheep() {
    let context = crate::loot::Context {
        tool: Some(crate::loot::Tool {
            item: Item::SHEARS,
            enchantments: &[],
        }),
        this_entity: true,
        ..Default::default()
    };
    let (mut game, player, id) = sheep("{NoAI:1b,Color:14b}", Item::SHEARS, 1);
    for seed in 0..12 {
        game.loot.world_seed = seed;
        game.loot.sequences = Default::default();
        let table = "minecraft:shearing/sheep/red";
        let drawn = game.roll_entity_loot(table, Some("minecraft:shearing/sheep"), &context);
        let wanted: i32 = drawn.iter().map(|stack| stack.count).sum();
        game.loot.sequences = Default::default();
        sheep_of(&mut game, id).set_shorn(false);
        let before = lying(&game).len();
        click(&mut game, player, id);
        assert_eq!(lying(&game).len() - before, wanted as usize, "{seed}");
    }
}

/// A sheep has the food of its own: wheat tempts it, readies it and gets a lamb.
#[test]
fn a_sheep_follows_wheat_eats_it_and_has_a_lamb() {
    let (mut game, player, first) = sheep("{NoAI:0b}", Item::WHEAT, 4);
    let playing = game.players.get_mut(&player).unwrap();
    playing.player.position[2] -= 6.0;
    for _ in 0..300 {
        game.tick();
        game.take_out(player);
    }
    let from = game.players[&player].player.position;
    let at = only(&game).position;
    let away = (at[0] - from[0]).hypot(at[2] - from[2]);
    assert!(away < 3.0, "{away}");
    let [x, y, z] = at;
    run(&mut game, &format!("summon sheep {x} {y} {}", z + 1.0));
    let ids: Vec<i32> = game.mobs().iter().map(|mob| mob.id).collect();
    let second = ids.into_iter().find(|&id| id != first).unwrap();
    for id in [first, second] {
        click(&mut game, player, id);
        assert!(sheep_of(&mut game, id).love > 0);
    }
    assert_eq!(held(&game, player).unwrap().count, 2);
    for _ in 0..400 {
        game.tick();
        game.take_out(player);
    }
    let lambs = game.mobs().iter().filter(|mob| mob.baby()).count();
    assert_eq!((game.mobs().iter().count(), lambs), (3, 1));
}

#[test]
fn the_others_are_shown_the_new_color() {
    let (mut game, player, id) = sheep("{NoAI:1b}", Item::RED_DYE, 2);
    for _ in 0..3 {
        game.tick();
    }
    game.take_out(player);
    click(&mut game, player, id);
    game.tick();
    let packets = received(&mut game, player).join("\n");
    assert!(packets.contains("Byte(14)"), "{packets}");
}

#[test]
fn a_new_sheep_draws_its_color_before_the_rest() {
    let (mut game, _) = ready();
    for seed in 0..40 {
        game.entities.random = LegacyRandom::new(seed);
        let mob = game.new_mob(&SHEEP, [4.5, -60.0, 4.5]);
        // The UUID is drawn from the same, before.
        game.entities.random = LegacyRandom::new(seed);
        game.random_uuid();
        let mut same = game.entities.random.clone();
        let biome = game.biome_at([4, -60, 4]);
        assert_eq!(mob.color(), drawn_color(biome, &mut same), "{seed}");
        let bonus = same.next_double() - same.next_double();
        let mut expected = Mob::new(&SHEEP, 1, 2, [0.0; 3]);
        expected.set_spawn_bonus(0.114_850_000_000_000_01 * bonus);
        let (got, wanted) = (mob.attributes(), expected.attributes());
        assert_eq!(format!("{got:?}"), format!("{wanted:?}"), "{seed}");
    }
}

/// Of a hundred thousand sheep of a climate, how many of each colour there are.
fn colors(biome: &str) -> [u32; 16] {
    let id = WORLDGEN_BIOME.registry.id(biome).unwrap();
    let mut random = LegacyRandom::new(7);
    let mut counts = [0; 16];
    for _ in 0..100_000 {
        counts[usize::from(drawn_color(Some(id), &mut random))] += 1;
    }
    counts
}

#[test]
fn the_colors_of_a_new_world_go_by_the_climate() {
    // The weights in a hundred of black, gray, light gray, brown, pink and white. The pink is
    // one in five hundred of the commonest.
    let (white, pink) = (0usize, 6usize);
    for (biome, common, rare) in [
        (
            "minecraft:plains",
            white,
            [(15, 5), (7, 5), (8, 5), (12, 3)],
        ),
        ("minecraft:desert", 12, [(7, 5), (8, 5), (0, 5), (15, 3)]),
        (
            "minecraft:snowy_plains",
            15,
            [(8, 5), (7, 5), (0, 5), (12, 3)],
        ),
    ] {
        let counts = colors(biome);
        let near = |color: usize, share: f64| {
            let got = f64::from(counts[color]) / 100_000.0;
            assert!((got - share).abs() < 0.004, "{biome} {color}: {got}");
        };
        for (color, weight) in rare {
            near(color, f64::from(weight) / 100.0);
        }
        near(common, 0.82 * 499.0 / 500.0);
        assert!(
            (100..250).contains(&counts[pink]),
            "{biome}: {}",
            counts[pink]
        );
        assert_eq!(
            counts.iter().filter(|&&count| count > 0).count(),
            6,
            "{biome}"
        );
    }
}

#[test]
fn two_colors_mix_as_their_dyes_craft() {
    let (mut game, _) = ready();
    // Red and white craft pink, blue and red purple, in either order.
    for (first, second, made) in [(14, 0, 6), (0, 14, 6), (11, 14, 10), (15, 0, 7)] {
        assert_eq!(game.mixed_color(first, second), made, "{first} {second}");
    }
    // No dye comes of red and green: one of the two, by a coin.
    let drawn: std::collections::BTreeSet<u8> = (0..64).map(|_| game.mixed_color(14, 13)).collect();
    assert_eq!(drawn.into_iter().collect::<Vec<_>>(), [13, 14]);
}

#[test]
fn a_lamb_has_the_mixed_color_of_its_parents() {
    let (mut game, player, first) = sheep("{NoAI:1b,Color:14b,InLove:600}", Item::STICK, 1);
    let [x, y, z] = game.players[&player].player.position;
    let line = format!("summon sheep {x} {y} {} {{NoAI:1b,InLove:600}}", z + 2.0);
    run(&mut game, &line);
    let second = game.mobs().iter().last().unwrap().id;
    sheep_of(&mut game, first).bred_with = Some(second);
    game.bear_young();
    let lamb = game.mobs().iter().find(|mob| mob.baby()).unwrap();
    assert_eq!(lamb.color(), 6);
}

#[test]
fn a_sheep_egg_on_a_sheep_makes_a_lamb_of_its_color() {
    let (mut game, player, id) = sheep("{NoAI:1b,Color:14b}", Item::SHEEP_SPAWN_EGG, 1);
    click(&mut game, player, id);
    let lamb = game.mobs().iter().find(|mob| mob.baby()).unwrap();
    assert_eq!(lamb.color(), 14);
}
