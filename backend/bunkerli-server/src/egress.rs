//! The server's outgoing traffic today against `DailyTraffic:LimitBytes`. Reservations are made in
//! memory and added to the day's total in the database every second, which also brings in what
//! other instances wrote. Instances together can go over by what they send in one interval.

use std::sync::{Arc, Mutex};

use anyhow::Result;

use crate::config::DailyTrafficOptions;
use crate::db::Db;
use crate::sql::args;
use crate::time::Clock;

const TODAY_SQL: &str = "SELECT CASE WHEN day = ?1 THEN bytes ELSE 0 END FROM daily_egress WHERE id = 1";

struct State {
    day: Option<String>,
    written: i64,
    unwritten: i64,
}

pub struct DailyBudget {
    db: Arc<Db>,
    clock: Clock,
    options: DailyTrafficOptions,
    state: Mutex<State>,
    flushing: tokio::sync::Mutex<()>,
}

impl DailyBudget {
    pub fn new(db: Arc<Db>, clock: Clock, options: DailyTrafficOptions) -> Self {
        Self { db, clock, options, state: Mutex::new(State { day: None, written: 0, unwritten: 0 }), flushing: Default::default() }
    }

    fn today(&self) -> String {
        self.clock.now().format("%Y-%m-%d").to_string()
    }

    /// Seconds until the next UTC midnight.
    pub fn retry_after(&self) -> i64 {
        let now = self.clock.now();
        let midnight = (now.date_naive() + chrono::Duration::days(1)).and_hms_opt(0, 0, 0).unwrap().and_utc();
        ((midnight - now).num_milliseconds() as f64 / 1000.0).ceil().max(1.0) as i64
    }

    pub fn reserve(&self, payload: i64, first: bool) -> bool {
        if self.options.limit_bytes == 0 {
            return true;
        }
        let overhead = (payload as i128 * self.options.overhead_percent as i128 + 99) / 100;
        let cost = (payload as i128 + overhead + if first { self.options.response_overhead_bytes as i128 } else { 0 })
            .min(i64::MAX as i128) as i64;
        let today = self.today();
        let mut state = self.state.lock().unwrap();
        if state.day.as_deref() != Some(&today) {
            let written = self.written_on(&today).unwrap_or(0);
            *state = State { day: Some(today), written, unwritten: 0 };
        }
        if state.written + state.unwritten > self.options.limit_bytes.saturating_sub(cost) {
            return false;
        }
        state.unwritten += cost;
        true
    }

    fn written_on(&self, day: &str) -> Result<i64> {
        let day = day.to_string();
        self.db.read_blocking(|c| c.query_one(TODAY_SQL, args![&day])?.get(0))
    }

    /// Adds what was reserved here since the last flush to the day's total and reads the total back.
    pub async fn flush(&self) -> Result<()> {
        let _flushing = self.flushing.lock().await;
        let (day, taken) = {
            let state = self.state.lock().unwrap();
            (state.day.clone(), state.unwritten)
        };
        let Some(day) = day else { return Ok(()) };
        let on = day.clone();
        let total: i64 = if taken == 0 {
            let db = self.db.clone();
            tokio::task::spawn_blocking(move || {
                db.read_blocking(|c| c.query_one(TODAY_SQL, args![&on])?.get(0))
            })
            .await??
        } else {
            self.db
                .write(move |c| {
                    c.query_opt(
                        "UPDATE daily_egress SET day = ?1, bytes = (CASE WHEN day = ?1 THEN bytes ELSE 0 END) + ?2
                         WHERE id = 1 AND day <= ?1 RETURNING bytes",
                        args![on, taken],
                    )?
                    .map_or(Ok(0), |r| r.get(0))
                })
                .await?
        };
        let mut state = self.state.lock().unwrap();
        if state.day.as_deref() == Some(&day) {
            state.unwritten -= taken;
            state.written = total;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock_at(dir: &std::path::Path, ms: i64) -> Clock {
        let file = dir.join("clock");
        std::fs::write(&file, ms.to_string()).unwrap();
        Clock::new(Some(file))
    }

    fn budget(db: &Arc<Db>, clock: &Clock, limit: i64, percent: i64, overhead: i64) -> DailyBudget {
        DailyBudget::new(db.clone(), clock.clone(), DailyTrafficOptions { limit_bytes: limit, overhead_percent: percent, response_overhead_bytes: overhead })
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn counts_payload_and_overhead_and_shares_it_across_instances_once_flushed() {
        let dir = crate::db::tests::tempdir();
        let db = Arc::new(Db::sqlite(&dir).unwrap());
        let clock = clock_at(&dir, 1_759_708_740_000);
        let first = budget(&db, &clock, 1000, 10, 100);
        assert!(first.reserve(800, true));
        first.flush().await.unwrap();
        let second = budget(&db, &clock, 1000, 10, 100);
        assert!(second.reserve(18, false));
        second.flush().await.unwrap();
        let third = budget(&db, &clock, 1000, 10, 100);
        assert!(!third.reserve(1, false));
        assert_eq!(third.retry_after(), 60);

        let mine = budget(&db, &clock_at(&dir, 1_759_795_200_000), 100, 0, 0);
        let other = budget(&db, &clock_at(&dir, 1_759_795_200_000), 100, 0, 0);
        assert!(mine.reserve(10, true));
        assert!(other.reserve(60, true));
        other.flush().await.unwrap();
        assert!(mine.reserve(30, true));
        mine.flush().await.unwrap();
        assert!(!mine.reserve(1, true));
        assert!(!mine.reserve(101, true));
        assert!(budget(&db, &clock, 0, 10, 0).reserve(i64::MAX, true));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
