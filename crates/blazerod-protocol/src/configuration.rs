//! `configuration` state (`network/protocol/configuration`). The packets also used by the `play`
//! state are in [`crate::common`] and [`crate::cookie`].

pub mod clientbound;
pub mod serverbound;
pub mod synchronization;

use crate::McString;
use crate::commands::Commands;
use crate::common::{clientbound as common_out, serverbound as common_in};
use crate::cookie::{CookieRequest, CookieResponse};
use crate::packet::{packet, packet_set};
use clientbound::{
    CodeOfConduct, FinishConfiguration, RegistryData, ResetChat, ShowDialog, UpdateEnabledFeatures,
};
use serverbound::AcceptCodeOfConduct;

packet! {
    /// `KnownPack`.
    pub struct KnownPack<'a> {
        pub namespace: McString<'a>,
        pub id: McString<'a>,
        pub version: McString<'a>,
    }
}

packet_set! {
    pub enum Serverbound<'a> in configuration::serverbound, complete {
        CLIENT_INFORMATION => ClientInformation(common_in::ClientInformation<'a>),
        COOKIE_RESPONSE => CookieResponse(CookieResponse<'a>),
        CUSTOM_PAYLOAD => CustomPayload(common_in::CustomPayload<'a>),
        FINISH_CONFIGURATION => FinishConfiguration(serverbound::FinishConfiguration),
        KEEP_ALIVE => KeepAlive(common_in::KeepAlive),
        PONG => Pong(common_in::Pong),
        RESOURCE_PACK => ResourcePack(common_in::ResourcePack),
        SELECT_KNOWN_PACKS => SelectKnownPacks(serverbound::SelectKnownPacks<'a>),
        CUSTOM_CLICK_ACTION => CustomClickAction(common_in::CustomClickAction<'a>),
        ACCEPT_CODE_OF_CONDUCT => AcceptCodeOfConduct(AcceptCodeOfConduct),
    }
}

packet_set! {
    pub enum Clientbound<'a> in configuration::clientbound, complete {
        COOKIE_REQUEST => CookieRequest(CookieRequest),
        CUSTOM_PAYLOAD => CustomPayload(common_out::CustomPayload<'a>),
        COMMANDS => Commands(Commands<'a>),
        DISCONNECT => Disconnect(common_out::Disconnect<'a>),
        FINISH_CONFIGURATION => FinishConfiguration(FinishConfiguration),
        KEEP_ALIVE => KeepAlive(common_out::KeepAlive),
        PING => Ping(common_out::Ping),
        RESET_CHAT => ResetChat(ResetChat),
        REGISTRY_DATA => RegistryData(RegistryData<'a>),
        RESOURCE_PACK_POP => ResourcePackPop(common_out::ResourcePackPop),
        RESOURCE_PACK_PUSH => ResourcePackPush(common_out::ResourcePackPush<'a>),
        POST_EFFECTS => PostEffects(common_out::PostEffects),
        STORE_COOKIE => StoreCookie(common_out::StoreCookie<'a>),
        TRANSFER => Transfer(common_out::Transfer<'a>),
        UPDATE_ENABLED_FEATURES => UpdateEnabledFeatures(UpdateEnabledFeatures),
        UPDATE_TAGS => UpdateTags(common_out::UpdateTags),
        SELECT_KNOWN_PACKS => SelectKnownPacks(clientbound::SelectKnownPacks<'a>),
        CUSTOM_REPORT_DETAILS => CustomReportDetails(common_out::CustomReportDetails<'a>),
        SERVER_LINKS => ServerLinks(common_out::ServerLinks<'a>),
        CLEAR_DIALOG => ClearDialog(common_out::ClearDialog),
        SHOW_DIALOG => ShowDialog(ShowDialog<'a>),
        CODE_OF_CONDUCT => CodeOfConduct(CodeOfConduct<'a>),
    }
}
