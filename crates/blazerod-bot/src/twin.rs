//! Play by named acts, for the same traces from both servers.

use std::fmt::Write;

use blazerod_data::EntityType;
use blazerod_protocol::play::LpVec3;
use blazerod_protocol::play::Serverbound;
use blazerod_protocol::play::Vec3;
use blazerod_protocol::play::clientbound::SignSide;
use blazerod_protocol::play::serverbound::Attack;
use blazerod_protocol::play::serverbound::{
    ChatCommand, ClientCommand, ContainerClick, ContainerClose, ContainerInput, Direction, Input,
    Interact, InteractionHand, PlayerAction, PlayerActionKind, PlayerCommand, PlayerCommandAction,
    Punch, SetCarriedItem, SignUpdate, UseItem, UseItemOn,
};
use blazerod_protocol::{BlockPos, List, McString, VarInt};

use crate::scenario::{input, place, position, settle, ticks};
use crate::server::Server;
use crate::{Bot, Result};

struct Play {
    server: Server,
    bots: Vec<Bot>,
    sequence: i32,
    trace: String,
}

impl Play {
    fn wait(&mut self, count: usize) -> Result {
        ticks(&mut self.bots, count)
    }

    fn console(&mut self, line: &str) -> Result {
        self.server.command(line)?;
        self.wait(6)
    }

    fn mark(&mut self, act: &str) {
        for bot in &mut self.bots {
            if let Some(trace) = &mut bot.trace {
                trace.push(format!("play #act {act}"));
            }
        }
    }

    fn send(&mut self, packet: Serverbound) -> Result {
        self.bots[0].play(packet)?;
        self.wait(4)
    }

    fn reset(&mut self) -> Result {
        self.mark("-");
        self.close()?;
        for line in [
            "time set noon",
            "fill -6 -60 -6 6 -55 6 air",
            "kill @e[type=!player]",
            "clear Alice",
            "effect clear Alice",
            "tp Alice 0.5 -60 0.5 0 0",
        ] {
            self.console(line)?;
        }
        self.wait(20)
    }

    fn give(&mut self, items: &[&str]) -> Result {
        for item in items {
            self.console(&format!("give Alice {item}"))?;
        }
        self.hold(0)
    }

    fn hold(&mut self, slot: i16) -> Result {
        self.send(Serverbound::SetCarriedItem(SetCarriedItem { slot }))
    }

    /// A right click on the top of the block at `x y z`.
    fn click(&mut self, x: i32, y: i32, z: i32) -> Result {
        self.sequence += 1;
        self.send(Serverbound::UseItemOn(UseItemOn {
            hand: InteractionHand::MainHand,
            position: BlockPos { x, y, z },
            face: Direction::Up,
            cursor_x: 0.5,
            cursor_y: 1.0,
            cursor_z: 0.5,
            inside: false,
            world_border: false,
            sequence: VarInt(self.sequence),
        }))
    }

    /// A right click on a face of the block at `x y z`.
    fn click_face(&mut self, [x, y, z]: [i32; 3], face: Direction, at: [f32; 3]) -> Result {
        self.sequence += 1;
        self.send(Serverbound::UseItemOn(UseItemOn {
            hand: InteractionHand::MainHand,
            position: BlockPos { x, y, z },
            face,
            cursor_x: at[0],
            cursor_y: at[1],
            cursor_z: at[2],
            inside: false,
            world_border: false,
            sequence: VarInt(self.sequence),
        }))
    }

    fn attack(&mut self, entity: i32) -> Result {
        self.send(Serverbound::Attack(Attack {
            entity_id: VarInt(entity),
        }))?;
        self.send(Serverbound::Punch(Punch {}))
    }

    fn sign(&mut self, [x, y, z]: [i32; 3], lines: [&str; 4]) -> Result {
        let [first, second, third, fourth] = lines.map(|line| McString(line.into()));
        self.send(Serverbound::SignUpdate(SignUpdate {
            position: BlockPos { x, y, z },
            first,
            second,
            third,
            fourth,
            side: SignSide::Front,
        }))?;
        self.wait(6)
    }

    fn targets(&self, kind: EntityType) -> Vec<i32> {
        let wanted = format!("EntityKind({kind:?})");
        let found = self.bots[0].entities.iter();
        found
            .filter(|(_, name)| *name == wanted)
            .map(|(id, _)| *id)
            .collect()
    }

    fn keys(&mut self, keys: Input) -> Result {
        input(&mut self.bots[0], keys)?;
        self.wait(10)
    }

    fn use_item(&mut self, held: usize) -> Result {
        self.sequence += 1;
        let sequence = VarInt(self.sequence);
        let (y_rot, x_rot) = self.bots[0].rotation;
        self.send(Serverbound::UseItem(UseItem {
            hand: InteractionHand::MainHand,
            sequence,
            y_rot,
            x_rot,
        }))?;
        self.wait(held)
    }

    fn action(&mut self, action: PlayerActionKind, x: i32, y: i32, z: i32) -> Result {
        self.sequence += 1;
        let sequence = VarInt(self.sequence);
        self.send(Serverbound::PlayerAction(PlayerAction {
            action,
            position: BlockPos { x, y, z },
            direction: 1,
            sequence,
        }))
    }

    fn slot(&mut self, slot: i16, input: ContainerInput) -> Result {
        let (window, state) = (self.bots[0].window, self.bots[0].state_id);
        self.send(Serverbound::ContainerClick(ContainerClick {
            container_id: VarInt(window),
            state_id: VarInt(state),
            slot,
            button: 0,
            input,
            changed: List(Vec::new()),
            carried: None,
        }))
    }

    fn close(&mut self) -> Result {
        let window = self.bots[0].window;
        self.send(Serverbound::ContainerClose(ContainerClose {
            container_id: VarInt(window),
        }))?;
        self.bots[0].window = 0;
        Ok(())
    }

    fn walk(&mut self, blocks: f64, step: f64) -> Result {
        let keys = Input {
            forward: true,
            ..Input::default()
        };
        input(&mut self.bots[0], keys)?;
        let from = position(&self.bots[0])?;
        let steps = (blocks.abs() / step).ceil() as u32;
        for i in 1..=steps {
            let z = from.z + blocks * f64::from(i) / f64::from(steps);
            place(&mut self.bots[0], Vec3 { z, ..from }, true)?;
            self.wait(1)?;
        }
        input(&mut self.bots[0], Input::default())?;
        self.wait(2)
    }

    fn command_of_player(&mut self, action: PlayerCommandAction) -> Result {
        let entity_id = VarInt(self.bots[0].entity_id);
        self.send(Serverbound::PlayerCommand(PlayerCommand {
            entity_id,
            action,
            data: VarInt(0),
        }))
    }

    fn target(&self, kind: EntityType) -> Option<i32> {
        let wanted = format!("EntityKind({kind:?})");
        let found = self.bots[0].entities.iter().rev();
        let mut found = found.filter(|(_, name)| *name == wanted);
        found.next().map(|(id, _)| *id)
    }
}

/// A workstation placed by hand, opened with the empty hand, and closed.
fn station(p: &mut Play, block: &str) -> Result {
    p.reset()?;
    p.mark(&format!("place-and-open {block}"));
    p.give(&[block])?;
    p.click(2, -61, 1)?;
    p.wait(6)?;
    p.hold(1)?;
    p.click(2, -60, 1)?;
    p.wait(10)?;
    p.close()?;
    p.wait(6)
}

fn act(p: &mut Play, name: &str) -> Result {
    match name {
        "move" => {
            p.reset()?;
            p.mark("walk");
            p.walk(4.0, 0.2)?;
            p.mark("sprint");
            p.command_of_player(PlayerCommandAction::StartSprinting)?;
            p.walk(5.0, 0.28)?;
            p.command_of_player(PlayerCommandAction::StopSprinting)?;
            p.mark("sneak");
            let sneak = Input {
                shift: true,
                ..Input::default()
            };
            input(&mut p.bots[0], sneak)?;
            p.wait(20)?;
            input(&mut p.bots[0], Input::default())?;
            p.wait(10)?;
            p.mark("jump");
            let ground = position(&p.bots[0])?;
            for up in [
                0.42, 0.75, 1.0, 1.17, 1.25, 1.17, 1.01, 0.76, 0.43, 0.02, 0.0,
            ] {
                let y = ground.y + up;
                place(&mut p.bots[0], Vec3 { y, ..ground }, up == 0.0)?;
                p.wait(1)?;
            }
            p.wait(10)?;
        }
        "inventory" => {
            p.reset()?;
            p.mark("inventory");
            p.give(&["stone 32", "oak_planks 4"])?;
            p.slot(36, ContainerInput::Pickup)?;
            p.slot(9, ContainerInput::Pickup)?;
            p.slot(37, ContainerInput::QuickMove)?;
            p.hold(2)?;
            p.close()?;
            p.wait(6)?;
        }
        "crafting" => {
            p.reset()?;
            p.mark("crafting-table");
            p.give(&["crafting_table", "oak_log 4"])?;
            p.click(2, -61, 1)?;
            p.hold(2)?;
            p.click(2, -60, 1)?;
            p.wait(10)?;
            p.slot(38, ContainerInput::QuickMove)?;
            p.wait(6)?;
            p.slot(0, ContainerInput::QuickMove)?;
            p.wait(6)?;
            p.close()?;
            p.wait(6)?;
        }
        "stations" => {
            for block in [
                "furnace",
                "grindstone",
                "stonecutter",
                "anvil",
                "enchanting_table",
                "loom",
                "cartography_table",
                "smithing_table",
                "brewing_stand",
                "barrel",
                "hopper",
                "dispenser",
                "shulker_box",
                "ender_chest",
                "beacon",
                "smoker",
                "lectern",
            ] {
                station(p, block)?;
            }
        }
        "chest" => {
            p.reset()?;
            p.mark("chest");
            p.give(&["chest", "diamond 5"])?;
            p.click(2, -61, 1)?;
            p.hold(1)?;
            p.click(2, -60, 1)?;
            p.hold(3)?;
            p.click(2, -60, 1)?;
            p.wait(10)?;
            p.slot(55, ContainerInput::QuickMove)?;
            p.wait(6)?;
            p.close()?;
            p.wait(10)?;
            p.click(2, -60, 1)?;
            p.wait(10)?;
            p.slot(0, ContainerInput::QuickMove)?;
            p.wait(6)?;
            p.close()?;
            p.wait(10)?;
        }
        "smelt" => {
            p.reset()?;
            p.mark("furnace-smelting");
            p.give(&["furnace", "raw_iron 2", "coal 2"])?;
            p.click(2, -61, 1)?;
            p.hold(3)?;
            p.click(2, -60, 1)?;
            p.wait(10)?;
            p.slot(31, ContainerInput::QuickMove)?;
            p.slot(32, ContainerInput::QuickMove)?;
            p.wait(240)?;
            p.slot(2, ContainerInput::QuickMove)?;
            p.wait(6)?;
            p.close()?;
            p.wait(6)?;
        }
        "doors" => {
            for block in [
                "oak_door",
                "lever",
                "oak_trapdoor",
                "stone_button",
                "oak_fence_gate",
            ] {
                p.reset()?;
                p.mark(&format!("place-and-use {block}"));
                p.give(&[block])?;
                p.click(2, -61, 1)?;
                p.wait(6)?;
                p.hold(1)?;
                p.click(2, -60, 1)?;
                p.wait(30)?;
                p.click(2, -60, 1)?;
                p.wait(30)?;
            }
        }
        "bed" => {
            p.reset()?;
            p.mark("bed");
            p.console("time set midnight")?;
            p.give(&["red_bed"])?;
            p.click(0, -61, 2)?;
            p.wait(6)?;
            p.hold(1)?;
            p.click(0, -60, 2)?;
            p.wait(140)?;
        }
        "eat" => {
            p.reset()?;
            p.mark("eat");
            p.give(&["golden_apple 2"])?;
            p.use_item(45)?;
            p.mark("drink");
            p.console("clear Alice")?;
            p.give(&["potion[potion_contents={potion:\"minecraft:swiftness\"}]"])?;
            p.use_item(45)?;
        }
        "throw" => {
            for item in ["snowball", "egg", "ender_pearl"] {
                p.reset()?;
                p.mark(&format!("throw {item}"));
                p.give(&[item])?;
                p.use_item(50)?;
            }
        }
        "bow" => {
            p.reset()?;
            p.mark("shoot-bow");
            p.give(&["bow", "arrow 8"])?;
            p.use_item(25)?;
            p.action(PlayerActionKind::ReleaseUseItem, 0, 0, 0)?;
            p.wait(40)?;
        }
        "cow" => {
            p.reset()?;
            p.mark("cow-appears");
            p.console("summon cow 0.5 -60 2.5 {NoAI:1b}")?;
            p.wait(20)?;
            let cow = p.target(EntityType::COW).ok_or("no cow")?;
            p.mark("hit-cow");
            p.send(Serverbound::Attack(Attack {
                entity_id: VarInt(cow),
            }))?;
            p.send(Serverbound::Punch(Punch {}))?;
            p.wait(30)?;
            p.mark("feed-cow");
            p.give(&["wheat 4"])?;
            p.send(Serverbound::Interact(Interact {
                entity_id: VarInt(cow),
                hand: InteractionHand::MainHand,
                location: LpVec3 {
                    x: 0.0,
                    y: 0.7,
                    z: 0.0,
                },
                using_secondary_action: false,
            }))?;
            p.wait(30)?;
        }
        "drop" => {
            p.reset()?;
            p.mark("drop");
            p.give(&["diamond 3"])?;
            p.action(PlayerActionKind::DropItem, 0, 0, 0)?;
            p.wait(60)?;
            p.mark("pick-up");
            p.walk(2.5, 0.2)?;
            p.wait(20)?;
        }
        "death" => {
            p.reset()?;
            p.mark("die");
            p.give(&["dirt 5"])?;
            p.console("kill Alice")?;
            p.wait(40)?;
            p.mark("respawn");
            p.send(Serverbound::ClientCommand(ClientCommand {
                action: VarInt(0),
            }))?;
            p.wait(60)?;
        }
        "gamemode" => {
            p.reset()?;
            for mode in ["creative", "spectator", "adventure", "survival"] {
                p.mark(&format!("gamemode {mode}"));
                p.console(&format!("gamemode {mode} Alice"))?;
                p.wait(20)?;
            }
        }
        "commands" => {
            p.reset()?;
            p.console("op Alice")?;
            p.wait(10)?;
            for command in [
                "help me",
                "list",
                "seed",
                "me waves",
                "msg Alice hello",
                "time query daytime",
                "gamerule random_tick_speed",
                "weather clear",
                "give @s stone 2",
                "setblock 3 -60 3 stone",
                "summon pig 3 -60 -3",
                "effect give @s speed 5",
                "experience add @s 7 levels",
                "tp @s 1.5 -60 1.5",
                "kil",
            ] {
                p.mark(&format!("command /{command}"));
                p.send(Serverbound::ChatCommand(ChatCommand {
                    command: McString(command.into()),
                }))?;
                p.wait(8)?;
            }
            p.console("deop Alice")?;
        }
        "second-player" => {
            p.reset()?;
            p.mark("second-joins");
            let address = p.server.address;
            p.bots.push(Bot::join(address, "Bob", true)?);
            settle(&mut p.bots)?;
            p.console("tp Bob 2.5 -60 2.5")?;
            p.wait(20)?;
            p.mark("second-moves-and-punches");
            let from = position(&p.bots[1])?;
            for i in 1..=10 {
                let x = from.x + f64::from(i) * 0.2;
                place(&mut p.bots[1], Vec3 { x, ..from }, true)?;
                p.wait(1)?;
            }
            p.bots[1].play(Serverbound::Punch(Punch {}))?;
            p.wait(10)?;
            p.mark("second-leaves");
            let mut bob = p.bots.pop().ok_or("no second player")?;
            bob.leave()?;
            p.wait(20)?;
            for line in bob.trace.take().unwrap_or_default() {
                let _ = writeln!(p.trace, "Bob {line}");
            }
        }
        "rejoin" => {
            p.reset()?;
            p.give(&["stone 5", "diamond_sword"])?;
            p.mark("leave");
            let mut alice = p.bots.pop().ok_or("no player")?;
            alice.leave()?;
            for line in alice.trace.take().unwrap_or_default() {
                let _ = writeln!(p.trace, "Alice {line}");
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
            let address = p.server.address;
            let mut again = Bot::join(address, "Alice", true)?;
            if let Some(trace) = &mut again.trace {
                trace.insert(0, "play #act join-again".into());
            }
            p.bots.push(again);
            settle(&mut p.bots)?;
            p.wait(20)?;
        }
        "grindstone-faces" => {
            let faces = [
                ("up", Direction::Up, [0.5, 1.0, 0.5]),
                ("down", Direction::Down, [0.5, 0.0, 0.5]),
                ("north", Direction::North, [0.5, 0.5, 0.0]),
                ("south", Direction::South, [0.5, 0.5, 1.0]),
                ("west", Direction::West, [0.0, 0.5, 0.5]),
                ("east", Direction::East, [1.0, 0.5, 0.5]),
            ];
            for (side, face, at) in faces {
                p.reset()?;
                p.console("setblock 2 -59 2 stone")?;
                p.give(&["grindstone"])?;
                p.mark(&format!("grindstone-on-{side}"));
                p.click_face([2, -59, 2], face, at)?;
                p.wait(10)?;
                p.hold(1)?;
                let [dx, dy, dz] = at.map(|c| (c * 2.0) as i32 - 1);
                p.click_face([2 + dx, -59 + dy, 2 + dz], face, at)?;
                p.wait(10)?;
                p.close()?;
                p.wait(5)?;
            }
        }
        "duel" => {
            p.reset()?;
            let address = p.server.address;
            let mut bob = Bot::join(address, "Bob", true)?;
            if let Some(trace) = &mut bob.trace {
                trace.insert(0, "play #act bob-joins".into());
            }
            p.bots.push(bob);
            settle(&mut p.bots)?;
            p.console("tp Bob 0.5 -60 2.5 180 0")?;
            p.wait(30)?;
            let bob = p.bots[1].entity_id;
            p.mark("seen-sneak-sprint");
            p.keys(Input {
                shift: true,
                ..Input::default()
            })?;
            p.keys(Input::default())?;
            p.command_of_player(PlayerCommandAction::StartSprinting)?;
            p.wait(10)?;
            p.command_of_player(PlayerCommandAction::StopSprinting)?;
            p.mark("seen-held-and-armor");
            p.give(&["stone 8", "iron_sword", "golden_apple 2", "bow", "arrow 4"])?;
            p.console("item replace entity Alice armor.head with iron_helmet")?;
            p.wait(10)?;
            p.mark("seen-place");
            p.click(2, -61, 1)?;
            p.wait(20)?;
            p.mark("seen-fist-hit");
            p.hold(5)?;
            p.wait(30)?;
            p.attack(bob)?;
            p.wait(30)?;
            p.mark("seen-sword-hit");
            p.hold(1)?;
            p.wait(30)?;
            p.attack(bob)?;
            p.wait(30)?;
            p.console("effect give Bob instant_health 1 2")?;
            p.console("tp Bob 0.5 -60 2.5 180 0")?;
            p.mark("place-then-hit");
            p.hold(0)?;
            p.wait(30)?;
            p.click(2, -61, -1)?;
            p.attack(bob)?;
            p.wait(30)?;
            p.console("effect give Bob instant_health 1 2")?;
            p.console("tp Bob 0.5 -60 2.5 180 0")?;
            p.mark("seen-eat");
            p.hold(2)?;
            p.use_item(45)?;
            p.mark("seen-bow");
            p.console("tp Bob 6.5 -60 6.5")?;
            p.hold(3)?;
            p.use_item(25)?;
            p.action(PlayerActionKind::ReleaseUseItem, 0, 0, 0)?;
            p.wait(30)?;
            p.mark("seen-drop-and-pickup");
            p.hold(0)?;
            p.action(PlayerActionKind::DropItem, 0, 0, 0)?;
            p.wait(60)?;
            p.console("tp Bob 0.5 -60 2.5 180 0")?;
            p.wait(30)?;
            p.mark("seen-death-respawn");
            p.console("kill Alice")?;
            p.wait(40)?;
            p.send(Serverbound::ClientCommand(ClientCommand {
                action: VarInt(0),
            }))?;
            p.wait(40)?;
            p.console("tp Alice 0.5 -60 0.5 0 0")?;
            p.wait(20)?;
            p.mark("bob-leaves");
            let mut bob = p.bots.pop().ok_or("no second player")?;
            bob.leave()?;
            p.wait(20)?;
            for line in bob.trace.take().unwrap_or_default() {
                let _ = writeln!(p.trace, "Bob {line}");
            }
            p.mark("-");
        }
        "reload" => {
            let pack = p.server.dir().join("world/datapacks/twin");
            let recipes = pack.join("data/twin/recipe");
            std::fs::create_dir_all(&recipes).map_err(|e| e.to_string())?;
            let meta = r#"{"pack":{"description":"twin","min_format":129,"max_format":129}}"#;
            let recipe = r#"{"type":"minecraft:smelting","ingredient":"minecraft:dirt","result":{"id":"minecraft:diamond"},"cookingtime":200}"#;
            std::fs::write(pack.join("pack.mcmeta"), meta).map_err(|e| e.to_string())?;
            std::fs::write(recipes.join("dirt.json"), recipe).map_err(|e| e.to_string())?;
            p.mark("reload-with-pack");
            p.console("reload")?;
            p.wait(100)?;
            p.mark("join-with-pack");
            let mut alice = p.bots.pop().ok_or("no player")?;
            alice.leave()?;
            for line in alice.trace.take().unwrap_or_default() {
                let _ = writeln!(p.trace, "Alice {line}");
            }
            let address = p.server.address;
            let mut again = Bot::join(address, "Alice", true)?;
            if let Some(trace) = &mut again.trace {
                trace.insert(0, "play #act join-with-pack".into());
            }
            p.bots.push(again);
            settle(&mut p.bots)?;
            p.wait(20)?;
        }
        "signs" => {
            p.reset()?;
            p.mark("sign-place");
            p.give(&["oak_sign 4", "red_dye", "glow_ink_sac", "honeycomb"])?;
            p.click(2, -61, 1)?;
            p.wait(10)?;
            p.mark("sign-write");
            p.sign([2, -60, 1], ["one", "two", "three", "four"])?;
            p.mark("sign-reopen");
            p.hold(5)?;
            p.click(2, -60, 1)?;
            p.wait(6)?;
            p.sign([2, -60, 1], ["one", "two", "three", "four"])?;
            for (slot, mark) in [
                (1, "sign-dye"),
                (2, "sign-glow"),
                (3, "sign-wax"),
                (5, "sign-waxed-click"),
            ] {
                p.mark(mark);
                p.hold(slot)?;
                p.click(2, -60, 1)?;
                p.wait(8)?;
            }
            p.mark("sign-on-a-wall");
            p.console("setblock 3 -60 3 stone")?;
            p.hold(0)?;
            p.click_face([3, -60, 3], Direction::North, [0.5, 0.5, 0.0])?;
            p.wait(10)?;
            p.sign([3, -60, 2], ["wall", "", "", ""])?;
            p.mark("sign-break-support");
            p.console("setblock 3 -60 3 air")?;
            p.wait(10)?;
        }
        "rails" => {
            p.reset()?;
            p.mark("rails-line-and-turn");
            p.give(&[
                "rail 16",
                "powered_rail 8",
                "detector_rail",
                "redstone_torch",
            ])?;
            for (x, z) in [(2, 1), (2, 2), (2, 3), (3, 3)] {
                p.click(x, -61, z)?;
                p.wait(4)?;
            }
            p.mark("rails-slope");
            p.console("setblock 4 -60 3 stone")?;
            p.click(4, -61, 2)?;
            p.click(4, -60, 3)?;
            p.wait(6)?;
            p.mark("rails-powered");
            p.hold(1)?;
            for z in 0..4 {
                p.click(-2, -61, z)?;
                p.wait(4)?;
            }
            p.hold(3)?;
            p.click(-3, -61, 0)?;
            p.wait(10)?;
            p.mark("rails-detector");
            p.hold(2)?;
            p.click(-4, -61, 2)?;
            p.wait(10)?;
            p.mark("rails-support-gone");
            p.console("setblock -2 -61 1 air")?;
            p.wait(10)?;
            p.console("setblock -2 -61 1 grass_block")?;
        }
        "dropper" => {
            p.reset()?;
            p.mark("dropper-fill");
            p.console("setblock 2 -60 2 dropper[facing=east]")?;
            p.give(&["dirt 3"])?;
            p.hold(1)?;
            p.click(2, -60, 2)?;
            p.wait(8)?;
            p.slot(36, ContainerInput::QuickMove)?;
            p.close()?;
            p.mark("dropper-drops");
            p.console("setblock 2 -60 3 redstone_block")?;
            p.wait(20)?;
            p.console("setblock 2 -60 3 air")?;
            p.wait(10)?;
            p.mark("dropper-into-chest");
            p.console("setblock 3 -60 2 chest")?;
            p.console("setblock 2 -60 3 redstone_block")?;
            p.wait(20)?;
            p.console("setblock 2 -60 3 air")?;
            p.wait(10)?;
            p.mark("dropper-chest-content");
            p.click(3, -60, 2)?;
            p.wait(8)?;
            p.close()?;
            p.mark("dropper-empty");
            p.console("setblock 4 -60 4 dropper")?;
            p.console("setblock 4 -60 5 redstone_block")?;
            p.wait(20)?;
        }
        "hopper" => {
            p.reset()?;
            p.console("setblock 2 -60 3 hopper[facing=east]")?;
            p.console("setblock 3 -60 3 chest")?;
            p.mark("hopper-fill");
            p.give(&["dirt 3"])?;
            p.hold(1)?;
            p.click(2, -60, 3)?;
            p.wait(8)?;
            p.slot(32, ContainerInput::QuickMove)?;
            p.wait(60)?;
            p.close()?;
            p.mark("hopper-chest-content");
            p.click(3, -60, 3)?;
            p.wait(8)?;
            p.close()?;
            p.mark("hopper-picks-up");
            p.console("setblock -2 -60 2 hopper")?;
            p.console("setblock -2 -58 2 dropper[facing=down]")?;
            p.hold(1)?;
            p.give(&["cobblestone 2"])?;
            p.hold(1)?;
            p.click(-2, -58, 2)?;
            p.wait(8)?;
            p.slot(36, ContainerInput::QuickMove)?;
            p.close()?;
            p.console("setblock -2 -58 3 redstone_block")?;
            p.wait(40)?;
            p.hold(1)?;
            p.click(-2, -60, 2)?;
            p.wait(8)?;
            p.close()?;
        }
        "pistons" => {
            p.reset()?;
            p.console("setblock 2 -60 2 piston[facing=up]")?;
            p.console("tp Alice 2.5 -59 2.5 0 0")?;
            p.wait(20)?;
            p.mark("piston-lifts-player");
            p.console("setblock 3 -60 2 redstone_block")?;
            p.wait(20)?;
            p.mark("piston-lets-down");
            p.console("setblock 3 -60 2 air")?;
            p.wait(20)?;
            p.console("setblock 2 -60 2 air")?;
            p.console("setblock -2 -60 2 sticky_piston[facing=east]")?;
            p.console("tp Alice -0.5 -60 2.5 0 0")?;
            p.wait(20)?;
            p.mark("piston-pushes-player");
            p.console("setblock -2 -60 3 redstone_block")?;
            p.wait(20)?;
            p.mark("piston-retracts");
            p.console("setblock -2 -60 3 air")?;
            p.wait(20)?;
            p.console("tp Alice 0.5 -60 0.5 0 0")?;
            p.console("setblock 3 -60 3 piston[facing=east]")?;
            p.console("setblock 4 -60 3 stone")?;
            p.wait(10)?;
            p.mark("piston-pushes-block");
            p.console("setblock 3 -60 4 redstone_block")?;
            p.wait(20)?;
            p.console("setblock 3 -60 4 air")?;
            p.wait(20)?;
        }
        "cartography" => {
            p.reset()?;
            p.mark("map-made");
            p.console("setblock 2 -60 2 cartography_table")?;
            p.give(&["map", "paper 4", "map", "glass_pane"])?;
            p.use_item(20)?;
            p.wait(20)?;
            p.mark("map-walk");
            p.walk(3.0, 0.2)?;
            p.wait(20)?;
            p.console("tp Alice 0.5 -60 0.5 0 0")?;
            p.mark("cartography-open");
            p.hold(5)?;
            p.click(2, -60, 2)?;
            p.wait(8)?;
            p.mark("cartography-enlarge");
            p.slot(30, ContainerInput::QuickMove)?;
            p.slot(31, ContainerInput::QuickMove)?;
            p.wait(8)?;
            p.slot(2, ContainerInput::QuickMove)?;
            p.wait(20)?;
            p.close()?;
            p.wait(10)?;
        }
        "hunt" => {
            p.reset()?;
            p.console("difficulty easy")?;
            p.console("time set midnight")?;
            p.mark("zombie-comes");
            p.console("summon zombie 0.5 -60 5.5 {IsBaby:0b}")?;
            p.wait(120)?;
            p.console("kill @e[type=zombie]")?;
            p.wait(30)?;
            p.console("effect give Alice instant_health 1 3")?;
            p.console("effect give Alice invisibility 60 0")?;
            p.wait(10)?;
            p.mark("zombie-misses-invisible");
            p.console("summon zombie 0.5 -60 5.5 {IsBaby:0b}")?;
            p.wait(60)?;
            p.console("difficulty peaceful")?;
            p.wait(10)?;
        }
        "note" => {
            p.reset()?;
            p.mark("note-placed");
            p.give(&["note_block"])?;
            p.click(2, -61, 1)?;
            p.hold(1)?;
            p.wait(6)?;
            p.mark("note-tuned");
            p.click(2, -60, 1)?;
            p.click(2, -60, 1)?;
            p.mark("note-hit");
            p.action(PlayerActionKind::StartDestroyBlock, 2, -60, 1)?;
            p.action(PlayerActionKind::AbortDestroyBlock, 2, -60, 1)?;
            p.mark("note-powered");
            p.console("setblock 3 -60 1 redstone_block")?;
            p.console("setblock 3 -60 1 air")?;
            p.mark("note-instrument");
            p.console("setblock 2 -61 1 gold_block")?;
            p.click(2, -60, 1)?;
            p.console("setblock 2 -61 1 grass_block")?;
        }
        "tnt" => {
            p.reset()?;
            p.mark("tnt-lit-by-hand");
            p.give(&["tnt", "flint_and_steel"])?;
            p.click(3, -61, 3)?;
            p.hold(1)?;
            p.click(3, -60, 3)?;
            p.wait(30)?;
            p.console("kill @e[type=tnt]")?;
            p.wait(10)?;
            p.mark("tnt-lit-by-signal");
            p.console("setblock -3 -60 3 tnt")?;
            p.console("setblock -4 -60 3 redstone_block")?;
            p.wait(30)?;
            p.console("kill @e[type=tnt]")?;
            p.wait(10)?;
        }
        "lightning" => {
            p.reset()?;
            p.mark("lightning");
            p.console("summon lightning_bolt 4 -60 4")?;
            p.wait(30)?;
        }
        "riptide" => {
            p.reset()?;
            p.mark("riptide");
            p.console("setblock 0 -60 0 water")?;
            p.give(&["trident[enchantments={riptide:2}]"])?;
            p.wait(10)?;
            p.use_item(16)?;
            p.action(PlayerActionKind::ReleaseUseItem, 0, 0, 0)?;
            p.wait(40)?;
        }
        "ender" => {
            p.reset()?;
            p.mark("ender-open");
            p.give(&["ender_chest", "diamond 5"])?;
            p.click(2, -61, 1)?;
            p.hold(2)?;
            p.click(2, -60, 1)?;
            p.wait(10)?;
            p.mark("ender-put");
            p.slot(55, ContainerInput::QuickMove)?;
            p.wait(6)?;
            p.close()?;
            p.wait(20)?;
            p.mark("ender-again");
            p.click(2, -60, 1)?;
            p.wait(10)?;
            p.close()?;
            p.wait(10)?;
        }
        "shulker" => {
            p.reset()?;
            p.mark("shulker-open");
            p.give(&["shulker_box", "diamond 5"])?;
            p.click(2, -61, 1)?;
            p.hold(2)?;
            p.click(2, -60, 1)?;
            p.wait(20)?;
            p.mark("shulker-put");
            p.slot(55, ContainerInput::QuickMove)?;
            p.wait(6)?;
            p.close()?;
            p.wait(20)?;
            p.mark("shulker-broken");
            p.console("setblock 2 -60 1 air destroy")?;
            p.wait(30)?;
        }
        "eggs" => {
            p.reset()?;
            p.mark("egg-on-block");
            p.give(&["cow_spawn_egg 2"])?;
            p.click(2, -61, 2)?;
            p.wait(20)?;
            p.console("kill @e[type=cow]")?;
            p.wait(30)?;
        }
        "campfire" => {
            p.reset()?;
            p.mark("campfire-placed");
            p.give(&["campfire", "beef 2"])?;
            p.click(2, -61, 1)?;
            p.hold(1)?;
            p.wait(10)?;
            p.mark("beef-on-fire");
            p.click(2, -60, 1)?;
            p.wait(10)?;
            p.mark("beef-cooks");
            p.wait(620)?;
        }
        "dispense" => {
            for item in [
                "arrow",
                "snowball",
                "egg",
                "water_bucket",
                "flint_and_steel",
                "cobblestone",
            ] {
                p.reset()?;
                p.console("setblock 2 -60 1 air")?;
                p.mark(&format!("dispenser-filled {item}"));
                p.give(&["dispenser", item])?;
                p.click(2, -61, 1)?;
                p.hold(2)?;
                p.click(2, -60, 1)?;
                p.wait(10)?;
                p.slot(37, ContainerInput::QuickMove)?;
                p.wait(6)?;
                p.close()?;
                p.wait(6)?;
                p.mark(&format!("dispense {item}"));
                p.console("setblock 2 -60 2 redstone_block")?;
                p.wait(30)?;
                p.console("setblock 2 -60 2 air")?;
                p.wait(10)?;
            }
        }
        "sword" => {
            p.reset()?;
            let sword = "diamond_sword[enchantments={sharpness:5,knockback:2,fire_aspect:2}]";
            p.give(&[sword])?;
            // Enough health to live through the blow, and so to be seen thrown and burning.
            let sturdy = "attributes:[{id:\"minecraft:max_health\",base:40}],Health:40f";
            for (mark, data) in [("sword-on-still-cow", "NoAI:1b,"), ("sword-on-cow", "")] {
                p.console(&format!("summon cow 0.5 -60 2.5 {{{data}{sturdy}}}"))?;
                p.wait(30)?;
                let cow = p.target(EntityType::COW).ok_or("no cow")?;
                p.mark(mark);
                p.attack(cow)?;
                p.wait(40)?;
                p.console("kill @e[type=cow]")?;
                p.wait(30)?;
            }
        }
        "blast" => {
            p.reset()?;
            p.console("summon cow -1.5 -60 4.5")?;
            // On peaceful an explosion does not hurt a player.
            p.console("difficulty normal")?;
            p.wait(20)?;
            p.mark("tnt-explodes");
            p.console("summon tnt 0.5 -60 5.5 {fuse:30s}")?;
            p.wait(60)?;
            p.mark("-");
            p.console("difficulty peaceful")?;
            p.console("effect give Alice instant_health 1 3")?;
            p.console("kill @e[type=!player]")?;
            p.console("fill -8 -63 -2 8 -62 14 dirt")?;
            p.console("fill -8 -61 -2 8 -61 14 grass_block")?;
            p.console("tp Alice 0.5 -60 0.5 0 0")?;
        }
        "knockback" => {
            p.reset()?;
            p.bots.push(Bot::join(p.server.address, "Bob", true)?);
            settle(&mut p.bots)?;
            p.console("difficulty normal")?;
            p.console("give Bob iron_sword[enchantments={knockback:2}]")?;
            p.console("tp Bob 0.5 -60 2.5 180 0")?;
            p.wait(40)?;
            p.mark("thrown-by-a-sword");
            let alice = VarInt(p.bots[0].entity_id);
            p.bots[1].play(Serverbound::Attack(Attack { entity_id: alice }))?;
            p.wait(30)?;
            p.mark("-");
            p.console("difficulty peaceful")?;
            p.console("effect give Alice instant_health 1 3")?;
            let mut bob = p.bots.pop().ok_or("no second player")?;
            bob.leave()?;
            p.console("tp Alice 0.5 -60 0.5 0 0")?;
        }
        "skeleton" => {
            p.reset()?;
            p.console("difficulty normal")?;
            p.console("time set midnight")?;
            p.mark("skeleton-shoots");
            p.console("summon skeleton 0.5 -60 9.5")?;
            p.wait(100)?;
            p.mark("-");
            p.console("difficulty peaceful")?;
            p.console("kill @e[type=!player]")?;
        }
        "sheep" => {
            p.reset()?;
            p.give(&["red_dye", "shears"])?;
            p.console("summon sheep 0.5 -60 2.5 {NoAI:1b,Color:0b}")?;
            p.wait(20)?;
            let sheep = p.target(EntityType::SHEEP).ok_or("no sheep")?;
            for (slot, mark) in [(0, "sheep-dyed"), (1, "sheep-shorn")] {
                p.hold(slot)?;
                p.mark(mark);
                p.send(Serverbound::Interact(Interact {
                    entity_id: VarInt(sheep),
                    hand: InteractionHand::MainHand,
                    location: LpVec3 {
                        x: 0.0,
                        y: 0.7,
                        z: 0.0,
                    },
                    using_secondary_action: false,
                }))?;
                p.wait(20)?;
            }
            p.console("kill @e[type=!player]")?;
            p.wait(30)?;
            p.mark("sheep-eats");
            // A lamb eats twenty times as often.
            p.console("summon sheep 0.5 -60 3.5 {Age:-24000,Sheared:1b}")?;
            p.wait(400)?;
            p.mark("-");
            p.console("kill @e[type=!player]")?;
            p.console("fill -16 -61 -12 16 -61 20 grass_block")?;
        }
        "recipes" => {
            p.reset()?;
            p.console("recipe take Alice *")?;
            for item in [
                "oak_log",
                "oak_planks 4",
                "cobblestone 8",
                "iron_ingot 3",
                "stick 2",
            ] {
                p.mark(&format!("given {item}"));
                p.console(&format!("give Alice {item}"))?;
                p.wait(10)?;
            }
            p.mark("picked-up coal");
            p.console("summon item 0.5 -60 0.5 {Item:{id:\"minecraft:coal\",count:1}}")?;
            p.wait(60)?;
            // What is known by then is sent again at the next join.
            p.mark("leave");
            let mut alice = p.bots.pop().ok_or("no player")?;
            alice.leave()?;
            for line in alice.trace.take().unwrap_or_default() {
                let _ = writeln!(p.trace, "Alice {line}");
            }
            std::thread::sleep(std::time::Duration::from_secs(1));
            let mut again = Bot::join(p.server.address, "Alice", true)?;
            if let Some(trace) = &mut again.trace {
                trace.insert(0, "play #act join-again".into());
            }
            p.bots.push(again);
            settle(&mut p.bots)?;
            p.wait(20)?;
        }
        "tools" => {
            p.reset()?;
            p.give(&["iron_axe", "iron_shovel", "honeycomb 2"])?;
            p.console("setblock 2 -60 1 oak_log")?;
            p.console("setblock -2 -60 1 copper_block")?;
            p.mark("axe-on-log");
            p.click(2, -60, 1)?;
            p.wait(10)?;
            p.hold(1)?;
            p.mark("shovel-on-grass");
            p.click(2, -61, 2)?;
            p.wait(10)?;
            p.hold(2)?;
            p.mark("honeycomb-on-copper");
            p.click(-2, -60, 1)?;
            p.wait(10)?;
            p.hold(0)?;
            p.mark("axe-on-waxed");
            p.click(-2, -60, 1)?;
            p.wait(10)?;
            p.console("setblock -2 -60 1 exposed_copper")?;
            p.mark("axe-on-exposed");
            p.click(-2, -60, 1)?;
            p.wait(10)?;
            p.console("setblock 2 -61 2 grass_block")?;
        }
        "shelf" => {
            p.reset()?;
            p.console("setblock 1 -59 2 oak_shelf[facing=north]")?;
            p.give(&["diamond 3", "emerald 2", "stick"])?;
            for (mark, x) in [("shelf-puts", 0.5), ("shelf-takes", 0.5)] {
                p.mark(mark);
                p.click_face([1, -59, 2], Direction::North, [x, 0.5, 0.0])?;
                p.wait(10)?;
            }
            p.console("setblock 1 -59 3 redstone_block")?;
            p.wait(6)?;
            p.mark("shelf-powered-swaps");
            p.click_face([1, -59, 2], Direction::North, [0.5, 0.5, 0.0])?;
            p.wait(10)?;
            p.mark("shelf-broken");
            p.console("setblock 1 -59 2 air destroy")?;
            p.wait(20)?;
        }
        "channeling" => {
            p.reset()?;
            p.console("weather thunder")?;
            p.wait(140)?;
            p.give(&["trident[enchantments={channeling:1}]"])?;
            p.console("summon cow 0.5 -60 6.5 {NoAI:1b}")?;
            p.console("tp Alice 0.5 -60 0.5 0 7")?;
            p.wait(20)?;
            p.mark("channeling-throw");
            p.use_item(20)?;
            p.action(PlayerActionKind::ReleaseUseItem, 0, 0, 0)?;
            p.wait(60)?;
            p.mark("-");
            p.console("weather clear")?;
            p.console("kill @e[type=!player]")?;
            p.console("fill -6 -60 -6 8 -55 10 air")?;
            p.wait(140)?;
        }
        "tnt-dispenser" => {
            p.reset()?;
            p.console("setblock 2 -60 2 dispenser[facing=south]")?;
            p.console("setblock 2 -59 2 hopper")?;
            p.console("summon item 2.5 -58 2.5 {Item:{id:\"minecraft:tnt\",count:1}}")?;
            p.wait(60)?;
            p.mark("dispenser-lights-tnt");
            p.console("setblock 2 -60 1 redstone_block")?;
            p.wait(30)?;
            p.mark("-");
            p.console("kill @e[type=tnt]")?;
            p.console("setblock 2 -60 1 air")?;
            p.console("setblock 2 -59 2 air")?;
        }
        "execute" => {
            p.reset()?;
            p.console("op Alice")?;
            p.console("summon cow 2.5 -60 4.5 {NoAI:1b}")?;
            p.console("summon cow -2.5 -60 4.5 {NoAI:1b}")?;
            for command in [
                "execute as @e[type=cow] run say moo",
                "execute as @e[type=cow] run data get entity @s Health",
                "execute at @e[type=cow] run setblock ~ ~2 ~ stone",
                "execute if block 0 -61 0 grass_block",
                "execute unless entity @e[type=pig]",
                "execute if entity @e[type=cow]",
                "execute if block 0 -61 0 stone run say never",
                "execute positioned 1 -60 1 rotated 90 0 run tp @s ^ ^ ^1",
                "execute in the_nether run seed",
            ] {
                p.mark(&format!("command /{command}"));
                p.send(Serverbound::ChatCommand(ChatCommand {
                    command: McString(command.into()),
                }))?;
                p.wait(10)?;
            }
            p.console("deop Alice")?;
            p.console("tp Alice 0.5 -60 0.5 0 0")?;
        }
        "two-cows" => {
            p.reset()?;
            p.mark("cows-appear");
            p.give(&["wheat 8"])?;
            p.console("summon cow 1.5 -60 2.5")?;
            p.console("summon cow -0.5 -60 2.5")?;
            let cows = p.targets(EntityType::COW);
            let [.., first, second] = cows[..] else {
                return Err("no two cows".into());
            };
            for (cow, mark) in [(first, "cow-fed-first"), (second, "cow-fed-second")] {
                p.mark(mark);
                p.send(Serverbound::Interact(Interact {
                    entity_id: VarInt(cow),
                    hand: InteractionHand::MainHand,
                    location: LpVec3 {
                        x: 0.0,
                        y: 0.7,
                        z: 0.0,
                    },
                    using_secondary_action: false,
                }))?;
            }
            p.mark("cows-breed");
            p.wait(400)?;
        }
        _ => return Err(format!("unknown act: {name}")),
    }
    Ok(())
}

/// Plays these acts, comma-separated, and returns the trace, the server's output and how it ended.
pub fn twin(server: Server, acts: &str) -> ((String, String), Result) {
    let mut play = Play {
        server,
        bots: Vec::new(),
        sequence: 0,
        trace: String::new(),
    };
    let result = run(&mut play, acts);
    for mut bot in std::mem::take(&mut play.bots) {
        for line in bot.trace.take().unwrap_or_default() {
            let _ = writeln!(play.trace, "Alice {line}");
        }
    }
    let _ = play.server.stop();
    let log = play.server.output();
    ((play.trace, log), result)
}

fn run(p: &mut Play, acts: &str) -> Result {
    for line in [
        "gamerule spawn_mobs false",
        "gamerule random_tick_speed 0",
        "gamerule advance_time false",
        "gamerule advance_weather false",
        "time set noon",
        "forceload add 0 0",
    ] {
        p.console(line)?;
    }
    let address = p.server.address;
    let mut bot = Bot::join(address, "Alice", true)?;
    if let Some(trace) = &mut bot.trace {
        trace.insert(0, "play #act join".into());
    }
    p.bots.push(bot);
    settle(&mut p.bots)?;
    p.console("tp Alice 0.5 -60 0.5 0 0")?;
    p.wait(40)?;
    for name in acts.split(',') {
        println!("act {name}");
        act(p, name)?;
    }
    p.mark("-");
    p.wait(5)
}
