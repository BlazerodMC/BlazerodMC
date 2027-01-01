//! What players say (`ServerGamePacketListenerImpl.handleChat`,
//! `PlayerList.broadcastChatMessage`), signed or not.

use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

use blazerod_data::synced::CHAT_TYPE;
use blazerod_protocol::common::serverbound::ChatVisibility;
use blazerod_protocol::play::clientbound::{PackedSignature, PlayerChat};
use blazerod_protocol::play::entity::{ChatSession, PlayerInfoUpdate, player_info};
use blazerod_protocol::signed_chat::Signature;
use blazerod_protocol::{ByteArray, List, McString, RawNbt, Uuid, VarInt};
use blazerod_text::{Color, Text};

use super::commands::network_nbt;
use super::level::Level;
use super::travel;
use super::{Clientbound, Error, Game, Out, Playing, decorated_name, encoded, system_chat};

/// A message whose signature the connection has verified, in its place in the chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedChat {
    pub signature: Box<Signature>,
    pub index: i32,
    /// In milliseconds.
    pub timestamp: i64,
    pub salt: i64,
    /// What the sender had seen when signing.
    pub last_seen: Vec<Signature>,
    /// Received too long after it was written to be trusted.
    pub expired: bool,
}

/// The chat session of a player, whose profile key the connection has verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatKey {
    pub session_id: u128,
    /// In milliseconds.
    pub expires_at: i64,
    pub public_key: Vec<u8>,
    pub key_signature: Vec<u8>,
}

impl ChatKey {
    /// What the player list says of it: nothing once expired (`ServerPlayer.getChatSession`).
    pub(super) fn shown(&self) -> Option<ChatSession<'_>> {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = since.map_or(0, |since| since.as_millis());
        (i128::from(self.expires_at) >= now.cast_signed()).then(|| ChatSession {
            session_id: Uuid(self.session_id),
            expires_at: self.expires_at,
            public_key: ByteArray(&self.public_key),
            key_signature: ByteArray(&self.key_signature),
        })
    }
}

impl Game {
    /// `resetPlayerChatState`: kept, and told to everyone, the player included.
    pub(super) fn set_chat_session(&mut self, id: i32, key: &ChatKey) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.chat_session = Some(Box::new(key.clone()));
        let update = encoded(&Clientbound::PlayerInfoUpdate(PlayerInfoUpdate {
            actions: player_info::INITIALIZE_CHAT,
            players: vec![playing.info()],
        }));
        let Ok(update) = update else { return };
        self.broadcast(&update);
    }

    /// `handleChat`: `signed` is what the connection verified, for a player with a chat
    /// session.
    pub(super) fn player_chat(&mut self, id: i32, message: &str, signed: Option<&SignedChat>) {
        let enforced = self.enforces_secure_profile();
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.client.chat_visibility == ChatVisibility::Hidden {
            // Sent even though the player hid the chat.
            if let Ok(packet) = refusal("chat.disabled.options") {
                playing.out.push(packet);
            }
            return;
        }
        // `SignedMessageChain.Decoder.unsigned`.
        if enforced && signed.is_none() {
            return self.refused_chat(id, "chat.disabled.missingProfileKey");
        }
        playing.acted();
        let (sender, name) = (playing.uuid, decorated_name(playing));
        let shown = Text::translatable("chat.type.text")
            .arg(name.clone())
            .arg(Text::literal(message.to_owned()));
        log::info!("{}{}", not_secure(signed), shown.plain());
        let bound = Bound {
            kind: "minecraft:chat",
            name: &name,
            target: None,
        };
        self.send_player_chat(&bound, sender, message, signed, None);
        let threshold = self.commands.chat_spam_threshold_seconds;
        self.detect_spam(id, threshold, |playing| &mut playing.chat_spam);
    }

    /// `handleMessageDecodeFailure`: the sender alone is told, and why.
    pub(super) fn refused_chat(&mut self, id: i32, reason: &str) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        playing.acted();
        let shown = Text::translatable(reason.to_owned()).plain();
        let name = &playing.name;
        log::warn!("Failed to update secure chat state for {name}: '{shown}'");
        if let Ok(packet) = refusal(reason) {
            playing.out.push(packet);
        }
    }

    /// A refused command is not run, and counts as one.
    pub(super) fn refused_command(&mut self, id: i32, reason: &str) {
        self.refused_chat(id, reason);
        let threshold = self.commands.spam_threshold_seconds;
        self.detect_spam(id, threshold, |playing| &mut playing.command_spam);
    }

    /// To `to`, or to every player, among those who read chat, each with its own count of
    /// them.
    pub(super) fn send_player_chat(
        &mut self,
        bound: &Bound,
        sender: u128,
        message: &str,
        signed: Option<&SignedChat>,
        to: Option<i32>,
    ) {
        let kind = CHAT_TYPE.registry.id(bound.kind);
        let (Some(kind), Some(name)) = (kind, network_nbt(bound.name)) else {
            return;
        };
        let target = bound.target.and_then(network_nbt);
        // `Instant.now`: an unsigned message is stamped by the server.
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let millis = since.map_or(0, |since| since.as_millis());
        let now = i64::try_from(millis).unwrap_or(i64::MAX);
        // In full: each connection puts the ids of its client's cache in their place.
        let last_seen = |signed: &SignedChat| {
            let full = |&signature| PackedSignature::Full(Box::new(signature));
            signed.last_seen.iter().map(full).collect()
        };
        let mut packet = PlayerChat {
            global_index: VarInt(0),
            sender: Uuid(sender),
            index: VarInt(signed.map_or(0, |signed| signed.index)),
            signature: signed.map(|signed| *signed.signature),
            content: McString(message.into()),
            timestamp: signed.map_or(now, |signed| signed.timestamp),
            salt: signed.map_or(0, |signed| signed.salt),
            last_seen: List(signed.map_or_else(Vec::new, last_seen)),
            unsigned_content: None,
            filter_mask: VarInt(0),
            chat_type: VarInt(i32::from(kind) + 1),
            name: RawNbt(&name),
            target_name: target.as_deref().map(RawNbt),
        };
        for playing in readers(&mut self.players, &mut self.others, to) {
            packet.global_index = VarInt(playing.chat_index);
            playing.chat_index = playing.chat_index.wrapping_add(1);
            let out = match (encoded(&Clientbound::PlayerChat(packet.clone())), signed) {
                (Ok(Out::Packet(body)), Some(signed)) => {
                    Out::Signed(body, signed.signature.clone())
                }
                (Ok(out), _) => out,
                (Err(_), _) => continue,
            };
            playing.out.push(out);
        }
    }
}

/// `ChatType.Bound`: how a message is shown.
pub(super) struct Bound<'a> {
    pub kind: &'a str,
    pub name: &'a Text,
    pub target: Option<&'a Text>,
}

/// The players a chat message reaches, of `to` or of all: `acceptsChatMessages`.
pub(super) fn readers<'a>(
    players: &'a mut BTreeMap<i32, Playing>,
    others: &'a mut [Level],
    to: Option<i32>,
) -> impl Iterator<Item = &'a mut Playing> {
    let asked =
        travel::everyone_mut(players, others).filter(move |&(id, _)| to.is_none_or(|to| to == id));
    let reading = |p: &&mut Playing| p.client.chat_visibility == ChatVisibility::Full;
    asked.map(|(_, playing)| playing).filter(reading)
}

fn refusal(key: &str) -> Result<Out, Error> {
    system_chat(&Text::translatable(key.to_owned()).color(Color::RED))
}

/// What the log says of a message nobody signed, or signed too long ago.
pub(super) fn not_secure(signed: Option<&SignedChat>) -> &'static str {
    match signed {
        Some(signed) if !signed.expired => "",
        _ => "[Not Secure] ",
    }
}

#[cfg(test)]
mod tests;
