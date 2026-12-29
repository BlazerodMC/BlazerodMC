//! A client of the configuration state, on the running binary.

use std::io::{self, Read, Write};
use std::net::TcpStream;

use blazerod_data::synced;
use blazerod_protocol::common::clientbound::CustomPayload;
use blazerod_protocol::common::serverbound::{
    ChatVisibility, ClientInformation, MainHand, ParticleStatus,
};
use blazerod_protocol::configuration::serverbound::{FinishConfiguration, SelectKnownPacks};
use blazerod_protocol::configuration::{Clientbound, KnownPack, Serverbound, synchronization};
use blazerod_protocol::handshake::ClientIntent;
use blazerod_protocol::login::Serverbound as Login;
use blazerod_protocol::login::serverbound::{Hello, LoginAcknowledged};
use blazerod_protocol::{
    Encode, FrameDecoder, FrameEncoder, List, McString, PROTOCOL_VERSION, Uuid,
};

use super::watch::Watch;
use super::{Server, frame, intention};

pub struct Client {
    pub stream: TcpStream,
    pub decoder: FrameDecoder,
    pub compression: Option<usize>,
    pub watch: Watch,
}

impl Client {
    /// Logs in and acknowledges it: the configuration starts.
    pub fn join(server: &Server, threshold: Option<usize>, intent: ClientIntent) -> Self {
        Self::join_as(server, "Notch", threshold, intent)
    }

    pub fn join_as(
        server: &Server,
        name: &str,
        threshold: Option<usize>,
        intent: ClientIntent,
    ) -> Self {
        let mut stream = server.connect();
        let hello = Login::Hello(Hello {
            name: McString(name.into()),
            profile_id: Uuid(0),
        });
        let start = intention(PROTOCOL_VERSION, intent, "localhost");
        stream.write_all(&[start, frame(&hello)].concat()).unwrap();
        let mut client = Self {
            stream,
            decoder: FrameDecoder::default(),
            compression: None,
            watch: Watch::new(server, name),
        };
        // `set_compression` and `login_finished`, or the latter alone.
        client.take(1 + usize::from(threshold.is_some()));
        let acknowledged = Login::LoginAcknowledged(LoginAcknowledged {});
        client.stream.write_all(&frame(&acknowledged)).unwrap();
        client.compression = threshold;
        client
    }

    pub fn encode(&self, packet: &impl Encode) -> Vec<u8> {
        let mut body = Vec::new();
        packet.encode(&mut body).unwrap();
        self.framed(&body)
    }

    pub fn framed(&self, body: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        FrameEncoder::default()
            .encode(body, self.compression, &mut bytes)
            .unwrap();
        bytes
    }

    pub fn send(&mut self, packet: Serverbound) {
        let bytes = self.encode(&packet);
        self.stream.write_all(&bytes).unwrap();
    }

    /// The next packet, or `None` once the server has closed.
    pub fn next(&mut self) -> Option<Vec<u8>> {
        match self.receive() {
            Ok(body) => Some(body),
            Err(None) => None,
            Err(Some(error)) => panic!("{}", self.watch.report(Some(&error))),
        }
    }

    /// The next packet, which is waited for: without one, the test fails with all that is
    /// known of the end.
    #[track_caller]
    pub fn packet(&mut self) -> Vec<u8> {
        match self.receive() {
            Ok(body) => body,
            Err(error) => panic!("{}", self.watch.report(error.as_ref())),
        }
    }

    /// The next packet, or what ended the connection: `None` when the server closed.
    fn receive(&mut self) -> Result<Vec<u8>, Option<io::Error>> {
        let mut buffer = [0; 4096];
        loop {
            if let Some(body) = self.decoder.next_packet(self.compression).unwrap() {
                self.watch.heard(&body);
                return Ok(body.into_owned());
            }
            let length = self.stream.read(&mut buffer)?;
            if length == 0 {
                return Err(None);
            }
            self.decoder.push(&buffer[..length]);
        }
    }

    pub fn take(&mut self, count: usize) -> Vec<Vec<u8>> {
        (0..count).map(|_| self.packet()).collect()
    }
}

pub fn client_information(language: &str) -> Serverbound<'_> {
    Serverbound::ClientInformation(ClientInformation {
        language: McString(language.into()),
        view_distance: 12,
        chat_visibility: ChatVisibility::Full,
        chat_colors: true,
        model_customisation: 0x7f,
        main_hand: MainHand::Right,
        text_filtering: false,
        allows_listing: true,
        particle_status: ParticleStatus::All,
    })
}

pub fn packs(known_packs: Vec<KnownPack>) -> Serverbound {
    Serverbound::SelectKnownPacks(SelectKnownPacks {
        known_packs: List(known_packs),
    })
}

pub fn known() -> Vec<KnownPack<'static>> {
    synchronization::select_known_packs().known_packs.0
}

pub fn finish() -> Serverbound<'static> {
    Serverbound::FinishConfiguration(FinishConfiguration {})
}

/// Brand, features and the question about the known packs.
pub fn assert_start(client: &mut Client) {
    let bodies = client.take(3);
    let expected = [
        Clientbound::CustomPayload(CustomPayload::Brand(McString("BlazerodMC".into()))),
        Clientbound::UpdateEnabledFeatures(synchronization::enabled_features().unwrap()),
        Clientbound::SelectKnownPacks(synchronization::select_known_packs()),
    ];
    for (body, expected) in bodies.iter().zip(expected) {
        assert_eq!(Clientbound::decode(body).unwrap(), expected);
    }
}

/// Every registry, the tags and `finish_configuration`.
pub fn assert_registries(client: &mut Client, knows_packs: bool) {
    assert_synchronized(client, knows_packs);
    let body = client.packet();
    assert_finish(&body);
}

/// Every registry and the tags. The server then prepares the chunks of the spawn.
pub fn assert_synchronized(client: &mut Client, knows_packs: bool) {
    for registry in synced::REGISTRIES {
        let body = client.packet();
        let data = synchronization::registry_data(registry, knows_packs).unwrap();
        assert_eq!(
            Clientbound::decode(&body).unwrap(),
            Clientbound::RegistryData(data)
        );
    }
    let body = client.packet();
    let tags = synchronization::update_tags().unwrap();
    assert_eq!(
        Clientbound::decode(&body).unwrap(),
        Clientbound::UpdateTags(tags)
    );
}

pub fn assert_finish(body: &[u8]) {
    assert!(
        matches!(
            Clientbound::decode(body),
            Ok(Clientbound::FinishConfiguration(_))
        ),
        "got {:?}",
        &body[..body.len().min(80)]
    );
}
