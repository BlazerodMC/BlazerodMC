//! Packets of the `play` state on joining the game. Bytes written by the vanilla 26.4.1 codecs
//! (`GameProtocols`), run by a Java program outside the repository from the same values.

use blazerod_data::Item;
use blazerod_protocol::commands::{Commands, Node};
use blazerod_protocol::common::clientbound as common;
use blazerod_protocol::ping::PongResponse;
use blazerod_protocol::play::item::ItemStack;
use blazerod_protocol::play::{Clientbound, GlobalPos, Vec3, clientbound::*};
use blazerod_protocol::*;

fn unhex(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}

fn bytes(value: &impl Encode) -> Vec<u8> {
    let mut out = Vec::new();
    value.encode(&mut out).unwrap();
    out
}

fn check(hex: &str, packet: Clientbound) {
    let body = unhex(hex);
    assert_eq!(bytes(&packet), body, "{packet:?}");
    assert_eq!(Clientbound::decode(&body), Ok(packet));
}

fn id(value: &str) -> Identifier {
    Identifier::parse(value).unwrap()
}

fn vec3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

fn book(open: bool, filtering: bool) -> BookSettings {
    BookSettings { open, filtering }
}

/// Component reduced to an NBT string.
const HI: &[u8] = &[8, 0, 2, b'h', b'i'];
const M: &[u8] = &[8, 0, 1, b'm'];

#[test]
fn entry_packets_match_vanilla() {
    use Clientbound as C;
    let place = GlobalPos {
        dimension: id("a:b"),
        position: BlockPos { x: 1, y: -2, z: 3 },
    };
    check(
        "3300000007000103613a62140a080001000303613a620103010103613a620000004000003ffe04c1ffffff0f0100",
        C::Login(Login {
            entity_id: 7,
            hardcore: false,
            levels: List(vec![id("a:b")]),
            max_players: VarInt(20),
            chunk_radius: VarInt(10),
            simulation_distance: VarInt(8),
            reduced_debug_info: false,
            show_death_screen: true,
            limited_crafting: false,
            spawn: SpawnInfo {
                dimension_type: VarInt(3),
                dimension: id("a:b"),
                game_type: GameType::Creative,
                previous_game_type: PreviousGameType(Some(GameType::Adventure)),
                is_flat: true,
                last_death_location: Some(place),
                portal_cooldown: VarInt(4),
                sea_level: VarInt(-63),
            },
            online_mode: true,
            enforces_secure_chat: false,
        }),
    );
    check(
        "33ffffffff01000102030100010303613a6200000000003f0001",
        C::Login(Login {
            entity_id: -1,
            hardcore: true,
            levels: List(vec![]),
            max_players: VarInt(1),
            chunk_radius: VarInt(2),
            simulation_distance: VarInt(3),
            reduced_debug_info: true,
            show_death_screen: false,
            limited_crafting: true,
            spawn: SpawnInfo {
                dimension_type: VarInt(3),
                dimension: id("a:b"),
                game_type: GameType::Survival,
                previous_game_type: PreviousGameType(None),
                is_flat: false,
                last_death_location: None,
                portal_cooldown: VarInt(0),
                sea_level: VarInt(63),
            },
            online_mode: false,
            enforces_secure_chat: true,
        }),
    );
    check(
        "0b0301",
        C::ChangeDifficulty(ChangeDifficulty {
            difficulty: Difficulty::Hard,
            locked: true,
        }),
    );
    check(
        "42053d4ccccd3dcccccd",
        C::PlayerAbilities(PlayerAbilities {
            flags: Abilities {
                invulnerable: true,
                can_fly: true,
                ..Abilities::default()
            },
            flying_speed: 0.05,
            walking_speed: 0.1,
        }),
    );
    check(
        "420a3f80000040000000",
        C::PlayerAbilities(PlayerAbilities {
            flags: Abilities {
                flying: true,
                instabuild: true,
                ..Abilities::default()
            },
            flying_speed: 1.0,
            walking_speed: 2.0,
        }),
    );
    check("6c08", C::SetHeldSlot(SetHeldSlot { slot: VarInt(8) }));
    check(
        "89010000",
        C::UpdateRecipes(UpdateRecipes {
            item_sets: List(Vec::new()),
            stonecutter_recipes: List(Vec::new()),
        }),
    );
    // One set: its name, then its items.
    check(
        "89010103613a62010500",
        C::UpdateRecipes(UpdateRecipes {
            item_sets: List(vec![(
                Identifier::parse("a:b").unwrap(),
                List(vec![VarInt(5)]),
            )]),
            stonecutter_recipes: List(Vec::new()),
        }),
    );
    // One recipe: an ingredient of one item (its number plus one), then an `item_stack` display
    // of two of item 3, without components.
    check(
        "8901000102010503020000",
        C::UpdateRecipes(UpdateRecipes {
            item_sets: List(Vec::new()),
            stonecutter_recipes: List(vec![StonecutterRecipe {
                ingredient: vec![Item::from_id(1).unwrap()],
                result: ItemStack::new(Item::from_id(3).unwrap(), 2),
            }]),
        }),
    );
    check(
        "230102030418",
        C::EntityEvent(EntityEvent {
            entity_id: 0x0102_0304,
            event: 24,
        }),
    );
    check(
        "1101000000",
        C::Commands(Commands {
            nodes: vec![Node::default()],
            root: 0,
        }),
    );
    check(
        "4e0100000101010000",
        C::RecipeBookSettings(RecipeBookSettings {
            crafting: book(true, false),
            furnace: book(false, true),
            blast_furnace: book(true, true),
            smoker: book(false, false),
        }),
    );
    check(
        "4c0001",
        C::RecipeBookAdd(RecipeBookAdd {
            entries: RecipeEntries::default(),
            replace: true,
        }),
    );
    // Each entry: its display ID, what is written of it, then its flags.
    let mut entries = RecipeEntries::default();
    entries.push(5, &[9, 8], RecipeEntries::HIGHLIGHT);
    entries.push(300, &[7], RecipeEntries::NOTIFICATION);
    check(
        "4c0205090802ac02070100",
        C::RecipeBookAdd(RecipeBookAdd {
            entries,
            replace: false,
        }),
    );
    // The window, then the display as it is.
    check(
        "4103020102",
        C::PlaceGhostRecipe(PlaceGhostRecipe {
            container_id: VarInt(3),
            display: Rest(&[2, 1, 2]),
        }),
    );
    check(
        "4d0205ac02",
        C::RecipeBookRemove(RecipeBookRemove {
            recipes: List(vec![VarInt(5), VarInt(300)]),
        }),
    );
    check(
        "7d080002686901",
        C::SystemChat(SystemChat {
            content: RawNbt(HI),
            overlay: true,
        }),
    );
    check(
        "4a053ff0000000000000c04e00000000000040040000000000003fe0000000000000bfd0000000000000401000000000000042b40000c234000000000109",
        C::PlayerPosition(PlayerPosition {
            teleport_id: VarInt(5),
            position: vec3(1.0, -60.0, 2.5),
            delta_movement: vec3(0.5, -0.25, 4.0),
            y_rot: 90.0,
            x_rot: -45.0,
            relatives: Relatives(0x109),
        }),
    );
    check(
        "590800016d0103090807",
        C::ServerData(ServerData {
            motd: RawNbt(M),
            icon: Some(ByteArray(&[9, 8, 7])),
        }),
    );
    check(
        "2d3ff0000000000000400000000000000040080000000000004010000000000000ac02f086a70e050f",
        C::InitializeBorder(InitializeBorder {
            center_x: 1.0,
            center_z: 2.0,
            old_size: 3.0,
            new_size: 4.0,
            lerp_time: VarLong(300),
            absolute_max_size: VarInt(29_999_984),
            warning_blocks: VarInt(5),
            warning_time: VarInt(15),
        }),
    );
    check(
        "5b3ff8000000000000c000000000000000",
        C::SetBorderCenter(SetBorderCenter {
            center_x: 1.5,
            center_z: -2.0,
        }),
    );
    check(
        "5c40690000000000004079000000000000ac02",
        C::SetBorderLerpSize(SetBorderLerpSize {
            old_size: 200.0,
            new_size: 400.0,
            lerp_time: VarLong(300),
        }),
    );
    check(
        "5d4069000000000000",
        C::SetBorderSize(SetBorderSize { size: 200.0 }),
    );
    check(
        "5eac02",
        C::SetBorderWarningDelay(SetBorderWarningDelay {
            warning_delay: VarInt(300),
        }),
    );
    check(
        "5f05",
        C::SetBorderWarningDistance(SetBorderWarningDistance {
            warning_blocks: VarInt(5),
        }),
    );
    check(
        "7400000000075bcd150102f02e3f0000003f800000",
        C::SetTime(SetTime {
            game_time: 123_456_789,
            clocks: List(vec![(
                VarInt(2),
                ClockState {
                    total_ticks: VarLong(6000),
                    partial_tick: 0.5,
                    rate: 1.0,
                },
            )]),
        }),
    );
    check(
        "6403613a620000023fffff8fc442b4000041200000",
        C::SetDefaultSpawnPosition(SetDefaultSpawnPosition {
            position: GlobalPos {
                dimension: id("a:b"),
                position: BlockPos {
                    x: 8,
                    y: -60,
                    z: -8,
                },
            },
            yaw: 90.0,
            pitch: 10.0,
        }),
    );
    check(
        "280d00000000",
        C::GameEvent(GameEvent {
            event: GameEventKind::LevelChunksLoadStart,
            param: 0.0,
        }),
    );
    check(
        "28033fc00000",
        C::GameEvent(GameEvent {
            event: GameEventKind::ChangeGameMode,
            param: 1.5,
        }),
    );
    check(
        "830141a0000001",
        C::TickingState(TickingState {
            tick_rate: 20.0,
            frozen: true,
        }),
    );
    check(
        "8401ac02",
        C::TickingStep(TickingStep { steps: VarInt(300) }),
    );
    check(
        "61fdffffff0fc801",
        C::SetChunkCacheCenter(SetChunkCacheCenter {
            x: VarInt(-3),
            z: VarInt(200),
        }),
    );
    check("0d", C::ChunkBatchStart(ChunkBatchStart {}));
    check(
        "0cc801",
        C::ChunkBatchFinished(ChunkBatchFinished {
            batch_size: VarInt(200),
        }),
    );
    check(
        "2700000007fffffffd",
        C::ForgetLevelChunk(ForgetLevelChunk { z: 7, x: -3 }),
    );
    check(
        &format!("1300012e{}", "00".repeat(47)),
        C::ContainerSetContent(ContainerSetContent {
            container_id: VarInt(0),
            state_id: VarInt(1),
            items: List(vec![ItemStack::EMPTY; 46]),
            carried: ItemStack::EMPTY,
        }),
    );
    check(
        "6b41a000001340a00000",
        C::SetHealth(SetHealth {
            health: 20.0,
            food: VarInt(19),
            saturation: 5.0,
        }),
    );
    check(
        "6a3f0000001ee807",
        C::SetExperience(SetExperience {
            progress: 0.5,
            level: VarInt(30),
            total: VarInt(1000),
        }),
    );
    check(
        "400102030405060708",
        C::PongResponse(PongResponse {
            time: 0x0102_0304_0506_0708,
        }),
    );
    // Body of `common` under the play state ID.
    check(
        "2e0000000000000009",
        C::KeepAlive(common::KeepAlive { id: 9 }),
    );
}

#[test]
fn entry_refusals() {
    let refused = |hex: &str, error: Error| {
        assert_eq!(Clientbound::decode(&unhex(hex)), Err(error), "{hex}");
    };
    // A collection that is supposed to be empty.
    let too_long = Error::TooLong { len: 1, max: 0 };
    refused("4c0101", too_long.clone());
    // A stack with a component that nobody knows how to read.
    refused("1300010101010100c801", Error::UnknownVariant(200));
    refused("13000103000000", Error::UnexpectedEnd);
    // 14 is not an event.
    refused("280e00000000", Error::UnknownVariant(14));
    // Out-of-range modes and difficulty: replaced as vanilla does.
    assert_eq!(
        Clientbound::decode(&unhex("0b0500")),
        Ok(Clientbound::ChangeDifficulty(ChangeDifficulty {
            difficulty: Difficulty::Easy,
            locked: false,
        }))
    );
    let mut reader = Reader::new(&[9]);
    assert_eq!(GameType::decode(&mut reader), Ok(GameType::Survival));
    let mut reader = Reader::new(&[10]);
    assert_eq!(
        PreviousGameType::decode(&mut reader),
        Ok(PreviousGameType(Some(GameType::Survival)))
    );
    // Unknown bits ignored.
    let mut reader = Reader::new(&[0xff; 4]);
    assert_eq!(Relatives::decode(&mut reader), Ok(Relatives(0x1ff)));
    assert_eq!(bytes(&Relatives(0xffff)), [0, 0, 1, 0xff]);
    let mut reader = Reader::new(&[0xf0]);
    assert_eq!(Abilities::decode(&mut reader), Ok(Abilities::default()));
}

/// Bodies of `common` under their play state IDs: the frames of `tests/configuration.rs`, reread by
/// vanilla's configuration codec and rewritten by its game codec.
#[test]
fn common_packets_use_play_ids() {
    for (name, hex) in [
        ("CookieRequest", "1603613a62"),
        (
            "CustomPayload",
            "190f6d696e6563726166743a6272616e640776616e696c6c61",
        ),
        ("Disconnect", "210800026869"),
        ("KeepAlive", "2e0000000000000009"),
        ("Ping", "3f00000009"),
        ("ResourcePackPop", "5200"),
        (
            "ResourcePackPush",
            "530000000000000000000000000000000101750261620100",
        ),
        ("PostEffects", "54010b6d696e6563726166743a70"),
        ("StoreCookie", "7b03613a62020102"),
        ("Transfer", "85010168dec7010101610162"),
        ("UpdateTags", "8a010103723a720103743a740200ac02"),
        ("CustomReportDetails", "8c0101016b0176"),
        ("ServerLinks", "8d01010109017a"),
        ("ClearDialog", "8f01"),
    ] {
        let body = unhex(hex);
        let packet = Clientbound::decode(&body).unwrap();
        assert!(format!("{packet:?}").starts_with(name), "{packet:?}");
        assert_eq!(bytes(&packet), body);
    }
}

#[test]
fn suggestion_and_disguised_chat_packets_match_vanilla() {
    use Clientbound as C;
    check(
        "10ac0200000102c3a9010800016d",
        C::CommandSuggestions(CommandSuggestions {
            id: VarInt(300),
            start: VarInt(0),
            length: VarInt(0),
            suggestions: List(vec![Suggestion {
                text: McString("é".into()),
                tooltip: Some(RawNbt(M)),
            }]),
        }),
    );
    check(
        "2208000268690508000653657276657200",
        C::DisguisedChat(DisguisedChat {
            content: RawNbt(HI),
            chat_type: VarInt(5),
            name: RawNbt(&[8, 0, 6, b'S', b'e', b'r', b'v', b'e', b'r']),
            target_name: None,
        }),
    );
    check(
        "22080002686905080006536572766572010800016d",
        C::DisguisedChat(DisguisedChat {
            content: RawNbt(HI),
            chat_type: VarInt(5),
            name: RawNbt(&[8, 0, 6, b'S', b'e', b'r', b'v', b'e', b'r']),
            target_name: Some(RawNbt(M)),
        }),
    );
}

/// `MessageSignature.Packed`: 0 then the signature, or the id in the cache plus one.
#[test]
fn a_packed_signature_is_in_full_or_an_id_of_the_cache() {
    let full = PackedSignature::Full(Box::new([7; 256]));
    let in_full = [vec![0], vec![7; 256]].concat();
    for (signature, wire) in [
        (full, in_full),
        (PackedSignature::Cached(0), vec![1]),
        (PackedSignature::Cached(127), vec![0x80, 1]),
    ] {
        assert_eq!(bytes(&signature), wire);
        let mut reader = Reader::new(&wire);
        assert_eq!(PackedSignature::decode(&mut reader), Ok(signature));
    }
    let past = PackedSignature::decode(&mut Reader::new(&[0x81, 2]));
    assert_eq!(past, Err(Error::UnknownVariant(257)));
}

#[test]
fn the_damage_event_matches_vanilla() {
    check(
        "1aac020a000000",
        Clientbound::DamageEvent(DamageEvent {
            entity_id: VarInt(300),
            source_type: VarInt(10),
            source_cause: VarInt(0),
            source_direct: VarInt(0),
            source_position: None,
        }),
    );
}

#[test]
fn the_scoreboard_packets_have_vanillas_bytes() {
    let name = McString("a".into());
    let text = [8, 0, 1, b'b'];
    check(
        "6d016100080001620000",
        Clientbound::SetObjective(SetObjective {
            name: name.clone(),
            change: 0,
            shown: Some(ShownObjective {
                display: RawNbt(&text),
                render: VarInt(0),
                format: None,
            }),
        }),
    );
    check(
        "6d016101",
        Clientbound::SetObjective(SetObjective {
            name: name.clone(),
            change: 1,
            shown: None,
        }),
    );
    check(
        "65010161",
        Clientbound::SetDisplayObjective(SetDisplayObjective {
            slot: VarInt(1),
            objective: name,
        }),
    );
}

#[test]
fn the_score_packets_have_vanillas_bytes() {
    let name = McString("a".into());
    check(
        "7101610162050000",
        Clientbound::SetScore(SetScore {
            owner: name.clone(),
            objective: McString("b".into()),
            score: VarInt(5),
            display: None,
            format: None,
        }),
    );
    // A display name, then each kind of number format: blank says nothing after its number.
    let text = [8, 0, 1, b'b'];
    for (hex, format) in [
        ("710161016205010800016201 00", (0, false)),
        ("71016101620501080001620102 08000162", (2, true)),
    ] {
        check(
            &hex.replace(' ', ""),
            Clientbound::SetScore(SetScore {
                owner: name.clone(),
                objective: McString("b".into()),
                score: VarInt(5),
                display: Some(RawNbt(&text)),
                format: Some(ShownNumberFormat {
                    kind: VarInt(format.0),
                    content: format.1.then_some(RawNbt(&text)),
                }),
            }),
        );
    }
    check(
        "510161010162",
        Clientbound::ResetScore(ResetScore {
            owner: name.clone(),
            objective: Some(McString("b".into())),
        }),
    );
    check(
        "51016100",
        Clientbound::ResetScore(ResetScore {
            owner: name,
            objective: None,
        }),
    );
}
