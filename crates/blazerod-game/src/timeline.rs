//! The timelines of vanilla's data (`Timeline`): the clock each runs on, its period and the
//! times it names (`ClockTimeMarker`).

use std::sync::LazyLock;

use blazerod_data::synced::{TIMELINE, WORLD_CLOCK};
use blazerod_nbt::{Compound, JavaString, Tag, read_network};

#[derive(Debug)]
pub(crate) struct Timeline {
    /// The clock's rank in the `world_clock` registry.
    pub clock: usize,
    pub period: Option<i64>,
    pub markers: Vec<Marker>,
}

#[derive(Debug)]
pub(crate) struct Marker {
    pub name: String,
    pub ticks: i64,
    pub in_commands: bool,
}

/// In the order of the registry. They are the synced ones, as generated.
pub(crate) static TIMELINES: LazyLock<Vec<Timeline>> = LazyLock::new(|| {
    let read = |nbt: &[u8]| match read_network(nbt, u64::MAX) {
        Ok((Some(Tag::Compound(timeline)), _)) => timeline,
        _ => Compound::new(),
    };
    let timelines = TIMELINE
        .values
        .iter()
        .map(|entry| timeline(&read(entry.nbt)));
    timelines.collect()
});

fn timeline(data: &Compound) -> Timeline {
    let clock = match data.get("clock") {
        Some(Tag::String(name)) => WORLD_CLOCK
            .registry
            .id(&name.to_string_lossy())
            .map(usize::from),
        _ => None,
    };
    let period = match data.get("period_ticks") {
        Some(&Tag::Int(period)) => Some(period.into()),
        _ => None,
    };
    let markers = match data.get("time_markers") {
        Some(Tag::Compound(markers)) => markers.iter().filter_map(marker).collect(),
        _ => Vec::new(),
    };
    Timeline {
        clock: clock.unwrap_or_default(),
        period,
        markers,
    }
}

/// `TimeMarkerInfo.CODEC`: its time alone, unless commands show it.
fn marker((name, value): (&JavaString, &Tag)) -> Option<Marker> {
    let (ticks, in_commands) = match value {
        &Tag::Int(ticks) => (ticks, false),
        Tag::Compound(full) => match (full.get("ticks"), full.get("show_in_commands")) {
            (Some(&Tag::Int(ticks)), shown) => (ticks, shown == Some(&Tag::Byte(1))),
            _ => return None,
        },
        _ => return None,
    };
    Some(Marker {
        name: name.to_string_lossy(),
        ticks: ticks.into(),
        in_commands,
    })
}

/// The marker of `clock` with this name, and the period of its timeline.
pub(crate) fn marker_of(clock: usize, name: &str) -> Option<(i64, Option<i64>)> {
    let timelines = TIMELINES.iter().filter(|timeline| timeline.clock == clock);
    timelines
        .flat_map(|timeline| {
            timeline
                .markers
                .iter()
                .map(move |marker| (timeline, marker))
        })
        .find(|(_, marker)| marker.name == name)
        .map(|(timeline, marker)| (marker.ticks, timeline.period))
}
