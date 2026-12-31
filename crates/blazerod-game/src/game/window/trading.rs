//! The window of a villager: who opens it, what closes it and what its trades do to the
//! villager (`Villager.startTrading`, `MerchantMenu.stillValid`, `AbstractVillager.notifyTrade`).

use blazerod_data::SoundEvent;
use blazerod_nbt::{Compound, Tag};
use blazerod_protocol::play::Clientbound;
use blazerod_protocol::play::clientbound::{ItemCost, MerchantOffer, MerchantOffers};
use blazerod_protocol::{List, VarInt};
use blazerod_text::Text;

use super::{Game, MERCHANT_MENU, Open, Playing};
use crate::entities::Store;
use crate::inventory::{Stack, Trading, wire_stack};
use crate::loot::{Cost, Offer};
use crate::mob::Mob;

/// What a villager may be from the eyes of the one who trades, beyond their interaction range.
const BEYOND: f64 = 4.0;
/// `notifyTradeUpdated`: the ticks which a villager keeps quiet after it has spoken.
const QUIET: i32 = 20;

/// The entries of the `Recipes` of a villager which are read as offers.
fn offers_of(mob: &Mob) -> Vec<Offer> {
    let Some(Tag::Compound(offers)) = mob.tag("Offers") else {
        return Vec::new();
    };
    let Some(Tag::List(recipes)) = offers.get("Recipes") else {
        return Vec::new();
    };
    recipes.iter().filter_map(Offer::load).collect()
}

/// Each trade of `made`, by its place among the offers read, has been used once more.
fn count_uses(mob: &mut Mob, made: &[usize]) {
    let Some(Tag::Compound(offers)) = mob.tag("Offers") else {
        return;
    };
    let mut offers: Compound = offers.clone();
    let Some(Tag::List(recipes)) = offers.get_mut("Recipes") else {
        return;
    };
    let read = recipes.iter().enumerate();
    let read = read.filter_map(|(at, one)| Offer::load(one).map(|_| at));
    let read: Vec<usize> = read.collect();
    for &place in made {
        let at = read.get(place).copied();
        if let Some(Tag::Compound(entry)) = at.and_then(|at| recipes.get_mut(at)) {
            let uses = entry.get("uses").and_then(Tag::as_int).unwrap_or(0);
            entry.insert("uses", Tag::Int(uses.saturating_add(1)));
        }
    }
    mob.set_tag("Offers", Tag::Compound(offers));
}

fn wire_cost(cost: &Cost) -> ItemCost {
    let mut raw = Compound::new();
    if let Some(components) = &cost.components {
        raw.insert("components", components.clone());
    }
    ItemCost {
        item: VarInt(cost.item.id().into()),
        count: VarInt(cost.count),
        components: List(wire_stack(&Stack::new(cost.item, 1, raw)).added),
    }
}

fn wire_offer(offer: &Offer) -> MerchantOffer {
    MerchantOffer {
        buy: wire_cost(&offer.buy),
        sell: wire_stack(&offer.sell),
        buy_b: offer.buy_b.as_ref().map(wire_cost),
        out_of_stock: offer.out_of_stock(),
        uses: offer.uses,
        max_uses: offer.max_uses,
        xp: offer.xp,
        special_price: offer.special_price,
        price_multiplier: offer.price_multiplier,
        demand: offer.demand,
    }
}

/// Whether the villager of the open window is gone, dead or too far.
pub(super) fn trader_gone(entities: &Store, playing: &Playing) -> bool {
    playing.trading().is_some_and(|villager| {
        !entities
            .get::<Mob>(villager)
            .is_some_and(|mob| !mob.dead() && playing.reaches_to_use(&mob.body.bounds(), BEYOND))
    })
}

impl Playing {
    /// The villager whose window is open.
    pub(in crate::game) fn trading(&self) -> Option<i32> {
        match self.window.open {
            Some(Open::Trading(villager)) => Some(villager),
            _ => None,
        }
    }

    /// `handleSelectTrade`.
    pub(in crate::game) fn select_trade(&mut self, item: i32) {
        if self.trading().is_none() {
            return;
        }
        self.player.inventory_mut().select_trade(item);
        self.body.equipment.touch();
        self.body.equipment.refresh();
    }
}

impl Game {
    /// `isTrading`: a villager serves one player at a time.
    pub(in crate::game) fn has_customer(&self, villager: i32) -> bool {
        let mut players = self.players.values();
        players.any(|playing| playing.trading() == Some(villager))
    }

    /// `Villager.startTrading`: the window, then its offers.
    pub(in crate::game) fn start_trading(&mut self, id: i32, villager: i32) {
        let Some(mob) = self.entities.store.get::<Mob>(villager) else {
            return;
        };
        let [_, job, level] = mob.villager_data();
        let offers = offers_of(mob);
        let xp = mob.tag("Xp").and_then(Tag::as_int).unwrap_or(0);
        let custom = mob.tag("CustomName").and_then(|tag| Text::from_nbt(tag).0);
        let job = u16::try_from(job)
            .ok()
            .and_then(blazerod_data::VillagerProfession::from_id);
        let Some(job) = job else {
            return;
        };
        let job = job.name();
        let job = job.strip_prefix("minecraft:").unwrap_or(job);
        let title = custom
            .unwrap_or_else(|| Text::translatable(format!("entity.minecraft.villager.{job}")));
        self.open_menu(id, MERCHANT_MENU, &title, Open::Trading(villager), &mut []);
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        if playing.trading() != Some(villager) {
            return;
        }
        let sent = offers.iter().map(wire_offer).collect();
        playing.player.inventory_mut().trading = Trading::new(offers);
        let packet = MerchantOffers {
            container_id: VarInt(playing.window.counter),
            offers: List(sent),
            level: VarInt(level),
            xp: VarInt(xp),
            show_progress: true,
            can_restock: true,
        };
        playing.send(&Clientbound::MerchantOffers(packet));
    }

    /// Before a click or a pick of the list: a window whose villager is gone hears neither.
    pub(in crate::game) fn close_if_trader_gone(&mut self, id: i32) {
        let gone = self
            .players
            .get(&id)
            .is_some_and(|playing| trader_gone(&self.entities.store, playing));
        if gone && let Some(playing) = self.players.get_mut(&id) {
            playing.close_window_of_server();
        }
    }

    /// After a click or a pick of the list: the villager counts the trades made and speaks of
    /// what the window now offers.
    pub(in crate::game) fn after_trading(&mut self, id: i32) {
        let Some(playing) = self.players.get_mut(&id) else {
            return;
        };
        let Some(villager) = playing.trading() else {
            return;
        };
        let inventory = playing.player.inventory_mut();
        let made = inventory.take_traded();
        let shown = inventory.take_offer_shown();
        let Some(mob) = self.entities.store.get_mut::<Mob>(villager) else {
            return;
        };
        let interval = mob.species.category.ambient_interval();
        if !made.is_empty() {
            count_uses(mob, &made);
            mob.ambient_time = -interval;
        }
        let Some(offered) = shown.filter(|_| mob.ambient_time > QUIET - interval) else {
            return;
        };
        mob.ambient_time = -interval;
        let pitch = mob.voice_pitch();
        let (at, volume) = (mob.position, mob.species.volume);
        let source = mob.species.category.sound_source();
        let sound = if offered {
            SoundEvent::ENTITY_VILLAGER_YES
        } else {
            SoundEvent::ENTITY_VILLAGER_NO
        };
        self.creature_sound(villager, at, sound.id().into(), source, (volume, pitch));
    }
}
