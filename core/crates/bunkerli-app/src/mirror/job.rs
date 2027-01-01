use std::sync::{Arc, Mutex};

use super::hub::MirrorHub;
use crate::jobs::gate::{AllGates, JobGate, NetworkGate, PowerGate, SettingGate};
use crate::jobs::store::JobStore;
use crate::jobs::{ActivityProgress, BoxFuture, Heads, Job, JobRun, ProgressFn, WorkUnit};

pub const MIRROR_JOB: &str = "mirror";

/// Keeps every second-store mirror up to date from this device. The work units are the mirrors
/// this device takes part in; one is behind when the confirmed head is not the one its last
/// complete run reached, unless it is waiting out a failure or another device's lease. Held when
/// mirroring is off on this device, by the network checks (hotspot, Wi-Fi only) and, while
/// "Conserve energy on battery" is on, by power (battery or Low Power Mode, which Run now
/// overrides). The copying itself, the lease and the
/// retry backoff are [super::MirrorService]'s.
pub struct MirrorSyncJob {
    hub: Arc<MirrorHub>,
    store: Arc<JobStore>,
    gate: Arc<AllGates>,
    seen: Mutex<Option<String>>,
}

impl MirrorSyncJob {
    pub fn new(hub: Arc<MirrorHub>, store: Arc<JobStore>) -> Arc<MirrorSyncJob> {
        let env = hub.env();
        let settings = env.settings.clone();
        let on = SettingGate::with_reason(Arc::new(move || settings.value().mirror_from_device), "Off on this device");
        let changed = on.clone();
        env.settings.add_listener(move || changed.notify_changed());
        let gate = Arc::new(AllGates(vec![
            on as Arc<dyn JobGate>,
            NetworkGate::new(env.network.clone(), env.settings.clone(), true),
            PowerGate::when_conserving(env.power.clone()),
        ]));
        Arc::new(MirrorSyncJob { hub, store, gate, seen: Mutex::new(None) })
    }
}

impl Job for MirrorSyncJob {
    fn name(&self) -> String {
        MIRROR_JOB.into()
    }

    fn gate(&self) -> Arc<dyn JobGate> {
        self.gate.clone()
    }

    fn wants_background(&self) -> bool {
        self.hub.env().settings.value().mirror_background && self.hub.mirrors().iter().any(|m| m.takes_part())
    }

    fn describe(&self, unit: &WorkUnit) -> String {
        format!("Copying the vault to {}", unit.label)
    }

    fn needs_run<'a>(&'a self, heads: &'a Heads, forced: bool) -> BoxFuture<'a, Result<Vec<WorkUnit>, String>> {
        Box::pin(async move {
            let Some(root) = heads.confirmed.clone() else { return Ok(Vec::new()) };
            *self.seen.lock().unwrap() = Some(root.clone());
            let now = chrono::Utc::now().timestamp_millis();
            Ok(self
                .hub
                .mirrors()
                .into_iter()
                .filter(|m| m.takes_part() && (forced || (self.store.of(MIRROR_JOB, &m.slot).done_at.as_deref() != Some(root.as_str()) && m.retry_at().is_none_or(|at| at <= now))))
                .map(|m| WorkUnit::new(m.slot.clone(), m.destination().map_or_else(|| m.slot.clone(), |d| d.label())))
                .collect())
        })
    }

    fn run<'a>(&'a self, run: JobRun, units: Vec<WorkUnit>) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            let hub = self.hub.clone();
            let hook = run.cancel.on_cancel(move || hub.stop_all("it was asked to stop"));
            for unit in &units {
                if run.cancel.is_cancelled() {
                    break;
                }
                let Some(mirror) = self.hub.by_slot(&unit.id) else { continue };
                let of = Arc::downgrade(&mirror);
                let progress: ProgressFn = Arc::new(move || {
                    let Some(m) = of.upgrade() else { return ActivityProgress::Indeterminate };
                    match (m.indexing(), m.progress_bytes()) {
                        (Some((done, total)), _) => ActivityProgress::Count { done, total, unit: "pack".into() },
                        (None, Some((done, total))) => ActivityProgress::Count { done, total, unit: "bytes".into() },
                        (None, None) => ActivityProgress::Indeterminate,
                    }
                });
                (run.start_unit)(unit, Some(progress));
                let done = mirror.run_once(run.forced).await;
                (run.finish_unit)(unit);
                if done {
                    let seen = self.seen.lock().unwrap().clone();
                    self.store.finished(MIRROR_JOB, &unit.id, seen, 0);
                }
            }
            run.cancel.remove_on_cancel(hook);
            Ok(())
        })
    }
}
