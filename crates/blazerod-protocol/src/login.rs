//! `login` state (`network/protocol/login` and `network/protocol/cookie`).

pub mod clientbound;
pub mod serverbound;

use crate::cookie::{CookieRequest, CookieResponse};
use crate::packet::packet_set;
use clientbound::{ApplyOptions, CustomQuery, LoginDisconnect, LoginFinished, SetupCompression};
use serverbound::{CustomQueryAnswer, Hello, LoginAcknowledged, OptionsApplied};

/// Bits of `options` (`ConnectionOptionsPacket`): encryption.
pub const OPTION_ENCRYPTION: u8 = 1;
/// Bits of `options` (`ConnectionOptionsPacket`): compression.
pub const OPTION_COMPRESSION: u8 = 2;

/// Limit of the content of a custom request and of its response.
pub const MAX_QUERY_PAYLOAD: usize = 1_048_576;

packet_set! {
    pub enum Serverbound<'a> in login::serverbound, complete {
        HELLO => Hello(Hello<'a>),
        KEY => Key(serverbound::Key<'a>),
        CUSTOM_QUERY_ANSWER => CustomQueryAnswer(CustomQueryAnswer<'a>),
        LOGIN_ACKNOWLEDGED => LoginAcknowledged(LoginAcknowledged),
        COOKIE_RESPONSE => CookieResponse(CookieResponse<'a>),
        OPTIONS_APPLIED => OptionsApplied(OptionsApplied),
    }
}

packet_set! {
    pub enum Clientbound<'a> in login::clientbound, complete {
        LOGIN_DISCONNECT => LoginDisconnect(LoginDisconnect<'a>),
        KEY => Key(clientbound::Key<'a>),
        LOGIN_FINISHED => LoginFinished(LoginFinished<'a>),
        SETUP_COMPRESSION => SetupCompression(SetupCompression),
        CUSTOM_QUERY => CustomQuery(CustomQuery<'a>),
        COOKIE_REQUEST => CookieRequest(CookieRequest),
        APPLY_OPTIONS => ApplyOptions(ApplyOptions),
    }
}
