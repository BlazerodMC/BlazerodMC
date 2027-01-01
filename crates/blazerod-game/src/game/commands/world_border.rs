//! `WorldBorderCommand`: `/worldborder add|center|damage|get|set|warning`.

use blazerod_protocol::commands::Bounds;
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{
    SetBorderCenter, SetBorderLerpSize, SetBorderSize, SetBorderWarningDelay,
    SetBorderWarningDistance,
};
use blazerod_protocol::{VarInt, VarLong};
use blazerod_text::Text;

use super::{Action, ConsoleOutput, Source};
use crate::command::{ArgumentType, NodeId, Tree, Value};
use crate::game::border::{MAX_CENTER, MAX_SIZE};
use crate::game::{Game, encoded};

#[derive(Debug, Clone, Copy)]
pub(super) enum Change {
    Add,
    Set,
    Center,
    DamageAmount,
    DamageBuffer,
    Get,
    WarningDistance,
    WarningTime,
}

pub(super) fn register(tree: &mut Tree<Action>, root: NodeId) {
    let border = tree.literal(root, "worldborder");
    tree.require(border, 2);
    // Makes `name <argument>` under `parent`, which runs `change`.
    let takes = |tree: &mut Tree<Action>, parent, name, argument, kind, change| {
        let literal = tree.literal(parent, name);
        let value = tree.argument(literal, argument, kind);
        tree.executes(value, Action::WorldBorder(change));
        value
    };
    let size = ArgumentType::Double(Bounds {
        min: Some(-MAX_SIZE),
        max: Some(MAX_SIZE),
    });
    let time = ArgumentType::Time(Some(0));
    let positive = ArgumentType::Float(Bounds {
        min: Some(0.0),
        max: None,
    });
    for (name, change) in [("add", Change::Add), ("set", Change::Set)] {
        let distance = takes(tree, border, name, "distance", size, change);
        let over = tree.argument(distance, "time", time);
        tree.executes(over, Action::WorldBorder(change));
    }
    let pos = ArgumentType::Vec2;
    takes(tree, border, "center", "pos", pos, Change::Center);
    let damage = tree.literal(border, "damage");
    let (amount, buffer) = (Change::DamageAmount, Change::DamageBuffer);
    takes(tree, damage, "amount", "damagePerBlock", positive, amount);
    takes(tree, damage, "buffer", "distance", positive, buffer);
    let get = tree.literal(border, "get");
    tree.executes(get, Action::WorldBorder(Change::Get));
    let warning = tree.literal(border, "warning");
    let whole = ArgumentType::Integer(Bounds {
        min: Some(0),
        max: None,
    });
    let (near, soon) = (Change::WarningDistance, Change::WarningTime);
    takes(tree, warning, "distance", "distance", whole, near);
    takes(tree, warning, "time", "time", time, soon);
}

/// `String.format("%.Nf")`: a tie of the shortest decimal form goes away from zero, where
/// `{:.N}` goes to the even digit.
pub(super) fn fixed(value: f64, decimals: usize) -> String {
    let text = value.abs().to_string();
    let (integer, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let fraction_digits = fraction.bytes().chain(std::iter::repeat(b'0'));
    let mut digits: Vec<u8> = integer
        .bytes()
        .chain(fraction_digits.take(decimals))
        .collect();
    if fraction
        .as_bytes()
        .get(decimals)
        .is_some_and(|&d| d >= b'5')
    {
        let nines = digits.iter().rev().take_while(|&&d| d == b'9').count();
        let carried = digits.len() - nines;
        digits[carried..].fill(b'0');
        match carried.checked_sub(1) {
            Some(last) => digits[last] += 1,
            None => digits.insert(0, b'1'),
        }
    }
    if decimals > 0 {
        digits.insert(digits.len() - decimals, b'.');
    }
    if value.is_sign_negative() {
        digits.insert(0, b'-');
    }
    String::from_utf8_lossy(&digits).into_owned()
}

/// What a change answers, and tells whoever plays.
type Done = (Text, Option<Clientbound<'static>>);

/// The message `commands.worldborder.<key>`.
fn message(key: &str) -> Text {
    Text::translatable(format!("commands.worldborder.{key}"))
}

impl Game {
    pub(super) fn world_border_command(
        &mut self,
        source: &Source,
        change: Change,
        arguments: &[(&str, Value)],
        output: &mut ConsoleOutput,
    ) {
        let before = self.border.size;
        let asked = arguments.first().map(|(_, value)| value);
        match self.change_border(source, change, arguments) {
            Ok((message, packet)) => {
                if let Some(Ok(packet)) = packet.map(|packet| encoded(&packet)) {
                    self.broadcast_level(&packet);
                }
                let told = !matches!(change, Change::Get);
                // How far the size moves, the value set, or the size read.
                let result = match (change, asked) {
                    // The difference of the two sizes, which rounding can bring under `more`.
                    (Change::Add, Some(&Value::Double(more))) => ((before + more) - before) as i32,
                    (Change::Set, Some(&Value::Double(size))) => (size - before) as i32,
                    (Change::DamageAmount | Change::DamageBuffer, Some(&Value::Float(set))) => {
                        set as i32
                    }
                    (_, Some(&Value::Integer(set))) => set,
                    (Change::Get, _) => (before + 0.5).floor() as i32,
                    _ => 0,
                };
                self.succeed(source, message, told, result, output);
            }
            Err(message) => self.fail(source, message, output),
        }
    }

    /// Changes the border, or says why not.
    #[allow(clippy::float_cmp)]
    fn change_border(
        &mut self,
        source: &Source,
        change: Change,
        arguments: &[(&str, Value)],
    ) -> Result<Done, Text> {
        // The only argument which is not a time, and the time.
        let first = arguments.first().map(|(_, value)| value);
        let time = arguments.iter().find_map(|(name, value)| match value {
            &Value::Integer(ticks) if *name == "time" => Some(ticks),
            _ => None,
        });
        let border = &mut self.border;
        let done = match (change, first) {
            (Change::Add, Some(&Value::Double(more))) => {
                let ticks = time.map_or(0, |time| border.transition().0 + i64::from(time));
                let size = border.size + more;
                return self.resize_border(size, ticks);
            }
            (Change::Set, Some(&Value::Double(size))) => {
                return self.resize_border(size, time.map_or(0, i64::from));
            }
            (Change::Center, Some(&Value::Vec2(pos))) => return self.move_border(source, pos),
            (Change::DamageAmount, Some(&Value::Float(amount))) => {
                if border.damage_per_block == f64::from(amount) {
                    return Err(message("damage.amount.failed"));
                }
                border.damage_per_block = amount.into();
                let shown = fixed(amount.into(), 2);
                (message("damage.amount.success").arg(shown), None)
            }
            (Change::DamageBuffer, Some(&Value::Float(distance))) => {
                if border.safe_zone == f64::from(distance) {
                    return Err(message("damage.buffer.failed"));
                }
                border.safe_zone = distance.into();
                let shown = fixed(distance.into(), 2);
                (message("damage.buffer.success").arg(shown), None)
            }
            (Change::WarningDistance, Some(&Value::Integer(blocks))) => {
                if border.warning_blocks == blocks {
                    return Err(message("warning.distance.failed"));
                }
                border.warning_blocks = blocks;
                let packet = SetBorderWarningDistance {
                    warning_blocks: VarInt(blocks),
                };
                let said = message("warning.distance.success").arg(blocks);
                (said, Some(Clientbound::SetBorderWarningDistance(packet)))
            }
            (Change::WarningTime, Some(&Value::Integer(ticks))) => {
                if border.warning_time == ticks {
                    return Err(message("warning.time.failed"));
                }
                border.warning_time = ticks;
                let packet = SetBorderWarningDelay {
                    warning_delay: VarInt(ticks),
                };
                let seconds = fixed(f64::from(ticks) / 20.0, 2);
                let said = message("warning.time.success").arg(seconds);
                (said, Some(Clientbound::SetBorderWarningDelay(packet)))
            }
            // `get`, which changes nothing.
            _ => return Ok((message("get").arg(fixed(border.size, 0)), None)),
        };
        border.dirty = true;
        Ok(done)
    }

    /// `setCenter`.
    #[allow(clippy::float_cmp)]
    fn move_border(&mut self, source: &Source, pos: crate::command::Vec2) -> Result<Done, Text> {
        let stance = self.stance(source);
        let [x, _, z] = stance.position;
        let [x, z] = pos.place([x, z], stance.rotation[1]).map(f64::from);
        if self.border.center == [x, z] {
            return Err(message("center.failed"));
        }
        if x.abs() > MAX_CENTER || z.abs() > MAX_CENTER {
            return Err(message("set.failed.far").arg(MAX_CENTER));
        }
        self.border.center = [x, z];
        self.border.dirty = true;
        let packet = SetBorderCenter {
            center_x: x,
            center_z: z,
        };
        let said = message("center.success").arg(fixed(x, 2)).arg(fixed(z, 2));
        Ok((said, Some(Clientbound::SetBorderCenter(packet))))
    }

    /// `setSize`, over `ticks` if there are any.
    #[allow(clippy::float_cmp, clippy::cast_possible_truncation)]
    fn resize_border(&mut self, size: f64, ticks: i64) -> Result<Done, Text> {
        let current = self.border.size;
        if current == size {
            return Err(message("set.failed.nochange"));
        }
        if size < 1.0 {
            return Err(message("set.failed.small"));
        }
        if size > MAX_SIZE {
            return Err(message("set.failed.big").arg(MAX_SIZE as f32));
        }
        self.border.dirty = true;
        let shown = fixed(size, 1);
        if ticks > 0 {
            self.border.lerp(current, size, ticks);
            let (left, target) = self.border.transition();
            let packet = SetBorderLerpSize {
                old_size: self.border.size,
                new_size: target,
                lerp_time: VarLong(left),
            };
            let way = match size > current {
                true => "set.grow",
                false => "set.shrink",
            };
            #[allow(clippy::cast_precision_loss)]
            let seconds = fixed(ticks as f64 / 20.0, 2);
            let said = message(way).arg(shown).arg(seconds);
            Ok((said, Some(Clientbound::SetBorderLerpSize(packet))))
        } else {
            self.border.resize(size);
            let packet = SetBorderSize { size };
            let said = message("set.immediate").arg(shown);
            Ok((said, Some(Clientbound::SetBorderSize(packet))))
        }
    }
}

#[cfg(test)]
mod tests;
