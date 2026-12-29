//! What every player is sent alike, encoded, compressed and framed once at startup.

use std::io;

use blazerod_data::synced;
use blazerod_protocol::common::clientbound::{
    CustomPayload, KnownLinkType, LinkLabel, ResourcePackPush, ServerLinks,
};
use blazerod_protocol::configuration::clientbound::{CodeOfConduct, FinishConfiguration};
use blazerod_protocol::configuration::{Clientbound, synchronization};
use blazerod_protocol::{Encode, Error, FrameEncoder, List, McString, RawNbt};

use super::super::connection::disconnect_reason as text_nbt;
use super::settings::is_web_link;
use crate::resource_pack::ServerPack;

/// `getServerModName`: vanilla answers `vanilla`, which a modified server must not.
const BRAND: &str = "BlazerodMC";

/// Ready to be written, in the format of the connections.
pub struct Content {
    /// The brand, the links if any, the enabled features and the question about the known
    /// packs.
    pub start: Vec<u8>,
    /// The registries and the tags, whole.
    pub full: Vec<u8>,
    /// The same, without the data the client has in the packs it knows.
    pub known: Vec<u8>,
    pub finish: Vec<u8>,
    /// The `code_of_conduct` of each language, `None` when it is too long to be sent.
    pub codes_of_conduct: Vec<(String, Option<Vec<u8>>)>,
    pub resource_pack: Option<Pack>,
}

pub struct Pack {
    /// A client which declines it is disconnected.
    pub required: bool,
    /// The `resource_pack_push`.
    pub frame: Result<Vec<u8>, Unsendable>,
}

/// Why the pack cannot be offered, which only shows when a client gets to it.
pub enum Unsendable {
    /// More than 40 characters: vanilla's packet cannot even be built.
    Hash,
    /// A URL or a prompt too long to be written.
    Packet,
}

impl Content {
    pub fn new(
        compression: Option<usize>,
        bug_report_link: &str,
        codes_of_conduct: &[(String, String)],
        pack: Option<&ServerPack>,
    ) -> io::Result<Self> {
        Self::encode(compression, bug_report_link, codes_of_conduct, pack).map_err(io::Error::other)
    }

    /// The code of conduct of `language`, or else the English one, or else the first.
    /// `None` without any.
    pub fn code_of_conduct(&self, language: &str) -> Option<&Option<Vec<u8>>> {
        let find = |wanted: &str| {
            let codes = &self.codes_of_conduct;
            codes.iter().find(|(language, _)| language == wanted)
        };
        let found = find(&language.to_lowercase()).or_else(|| find("en_us"));
        found
            .or(self.codes_of_conduct.first())
            .map(|(_, frame)| frame)
    }

    fn encode(
        compression: Option<usize>,
        bug_report_link: &str,
        codes_of_conduct: &[(String, String)],
        pack: Option<&ServerPack>,
    ) -> Result<Self, Error> {
        let mut encoder = FrameEncoder::default();
        let mut body = Vec::new();
        let mut frames = |packets: &[Clientbound]| {
            let mut out = Vec::new();
            for packet in packets {
                body.clear();
                packet.encode(&mut body)?;
                encoder.encode(&body, compression, &mut out)?;
            }
            // It is kept as long as the server runs.
            out.shrink_to_fit();
            Ok::<_, Error>(out)
        };
        let brand = CustomPayload::Brand(McString(BRAND.into()));
        let mut start = vec![Clientbound::CustomPayload(brand)];
        // A link longer than a string may be is no better than a malformed one.
        if is_web_link(bug_report_link) && bug_report_link.encode_utf16().count() <= 32767 {
            let link = (
                LinkLabel::Known(KnownLinkType::BugReport),
                McString(bug_report_link.into()),
            );
            start.push(Clientbound::ServerLinks(ServerLinks {
                links: List(vec![link]),
            }));
        } else if !bug_report_link.is_empty() {
            log::warn!("Failed to parse bug link {bug_report_link}");
        }
        start.extend([
            Clientbound::UpdateEnabledFeatures(synchronization::enabled_features()?),
            Clientbound::SelectKnownPacks(synchronization::select_known_packs()),
        ]);
        let start = frames(&start)?;
        let mut registries = |knows_packs| {
            let registries = synced::REGISTRIES.iter().map(|registry| {
                synchronization::registry_data(registry, knows_packs).map(Clientbound::RegistryData)
            });
            let mut packets = registries.collect::<Result<Vec<_>, _>>()?;
            packets.push(Clientbound::UpdateTags(synchronization::update_tags()?));
            frames(&packets)
        };
        let full = registries(false)?;
        let known = registries(true)?;
        let finish = frames(&[Clientbound::FinishConfiguration(FinishConfiguration {})])?;
        let codes_of_conduct = codes_of_conduct.iter().map(|(language, text)| {
            let code_of_conduct = McString(text.as_str().into());
            let packet = Clientbound::CodeOfConduct(CodeOfConduct { code_of_conduct });
            (language.clone(), frames(&[packet]).ok())
        });
        let codes_of_conduct = codes_of_conduct.collect();
        let resource_pack = pack.map(|pack| {
            let mut push = || {
                let prompt = match &pack.prompt {
                    Some(prompt) => Some(text_nbt(prompt)?),
                    None => None,
                };
                let packet = Clientbound::ResourcePackPush(ResourcePackPush {
                    id: pack.id,
                    url: McString(pack.url.as_str().into()),
                    hash: McString(pack.hash.as_str().into()),
                    required: pack.required,
                    prompt: prompt.as_deref().map(RawNbt),
                });
                frames(&[packet]).ok()
            };
            let frame = if pack.hash.encode_utf16().count() > 40 {
                Err(Unsendable::Hash)
            } else {
                push().ok_or(Unsendable::Packet)
            };
            Pack {
                required: pack.required,
                frame,
            }
        });
        Ok(Self {
            resource_pack,
            codes_of_conduct,
            start,
            full,
            known,
            finish,
        })
    }
}
