//! `rate-limit`, as `Connection.tickSecond` and `RateKickingConnection` do it: once a
//! second of 20 server ticks, the packets received are averaged, and a connection whose
//! average passes the limit is put out.

use std::future::pending;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use blazerod_text::Text;

use super::login::ticks_reach;

/// The ticks between two averages.
const PERIOD: u64 = 20;

/// What one connection received, from its start to its end.
pub struct Meter {
    /// Packets per second, 0 or less to let everything through.
    limit: i32,
    pub ticks: Arc<AtomicU64>,
    /// The tick at which the current second ends.
    next: u64,
    received: u32,
    average: f32,
    /// The first average over the limit: vanilla puts out at that second, however many
    /// ended since it was last looked at.
    over: Option<f32>,
}

impl Meter {
    pub fn new(limit: i32, ticks: Arc<AtomicU64>) -> Self {
        // The first average is taken at the first tick of the connection.
        let next = ticks.load(Ordering::Relaxed) + 1;
        Self {
            limit,
            ticks,
            next,
            received: 0,
            average: 0.0,
            over: None,
        }
    }

    /// Averages the seconds which have ended.
    fn roll(&mut self) {
        while self.ticks.load(Ordering::Relaxed) >= self.next {
            // `Mth.lerp(0.75F, received, average)`.
            let received = std::mem::take(&mut self.received) as f32;
            self.average = received + 0.75 * (self.average - received);
            self.next += PERIOD;
            if self.average > self.limit as f32 {
                self.over.get_or_insert(self.average);
            }
        }
    }

    /// Counts one packet received.
    pub fn count(&mut self) {
        self.roll();
        self.received += 1;
    }

    /// Completes once the average passes the limit, never without one. Cancel safe.
    pub async fn exceeded(&mut self) {
        if self.limit <= 0 {
            return pending().await;
        }
        let average = loop {
            self.roll();
            if let Some(average) = self.over {
                break average;
            }
            ticks_reach(&self.ticks, self.next).await;
        };
        log::warn!("Player exceeded rate-limit (sent {average:?} packets per second)");
    }
}

/// What a client over the limit is told.
pub fn reason() -> Text {
    Text::translatable("disconnect.exceeded_packet_rate")
}

#[cfg(test)]
impl Default for Meter {
    fn default() -> Self {
        Self::new(0, Arc::default())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use tokio::time::timeout;

    use super::*;

    /// Whether the connection is put out once `packets` came in the second which `ticks`
    /// then ends.
    async fn second(meter: &mut Meter, ticks: &AtomicU64, packets: u32) -> bool {
        (0..packets).for_each(|_| meter.count());
        ticks.fetch_add(PERIOD, Ordering::Relaxed);
        timeout(Duration::from_millis(1), meter.exceeded())
            .await
            .is_ok()
    }

    /// Each second weighs a quarter of the average, so a short burst passes.
    #[tokio::test(start_paused = true)]
    async fn the_average_is_smoothed_and_must_pass_the_limit() {
        let ticks = Arc::new(AtomicU64::new(7));
        let mut meter = Meter::new(100, ticks.clone());
        // 100, then 100 * 0.75 + 25: equal to the limit is not over it.
        assert!(!second(&mut meter, &ticks, 400).await);
        assert_eq!(meter.average, 100.0);
        assert!(!second(&mut meter, &ticks, 100).await);
        assert_eq!(meter.average, 100.0);
        assert!(second(&mut meter, &ticks, 101).await);
        assert_eq!(meter.average, 100.25);
    }

    #[tokio::test(start_paused = true)]
    async fn a_second_is_20_ticks_and_the_first_one_ends_at_once() {
        let ticks = Arc::new(AtomicU64::new(7));
        let mut meter = Meter::new(10, ticks.clone());
        (0..40).for_each(|_| meter.count());
        let soon = Duration::from_millis(1);
        assert!(timeout(soon, meter.exceeded()).await.is_err());
        ticks.fetch_add(1, Ordering::Relaxed);
        assert!(timeout(soon, meter.exceeded()).await.is_err());
        assert_eq!(meter.average, 10.0);
        (0..44).for_each(|_| meter.count());
        ticks.fetch_add(PERIOD - 1, Ordering::Relaxed);
        assert!(timeout(soon, meter.exceeded()).await.is_err());
        ticks.fetch_add(1, Ordering::Relaxed);
        // It wakes on its own.
        timeout(Duration::from_secs(2), meter.exceeded())
            .await
            .unwrap();
        assert_eq!(meter.average, 18.5);
    }

    /// A server which catches up may end two seconds between two looks.
    #[tokio::test(start_paused = true)]
    async fn a_second_over_the_limit_is_not_forgotten() {
        let ticks = Arc::new(AtomicU64::new(0));
        let mut meter = Meter::new(100, ticks.clone());
        (0..500).for_each(|_| meter.count());
        ticks.fetch_add(PERIOD + 1, Ordering::Relaxed);
        timeout(Duration::from_millis(1), meter.exceeded())
            .await
            .unwrap();
        assert_eq!((meter.over, meter.average), (Some(125.0), 93.75));
    }

    #[tokio::test(start_paused = true)]
    async fn no_limit_lets_everything_through() {
        for limit in [0, -1] {
            let ticks = Arc::new(AtomicU64::new(0));
            let mut meter = Meter::new(limit, ticks.clone());
            assert!(!second(&mut meter, &ticks, 100_000).await);
        }
    }
}
