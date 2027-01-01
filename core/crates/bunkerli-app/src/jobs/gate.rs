//! What must hold for a background job to run (`job_gate.dart`, `power_policy.dart`).

use std::sync::{Arc, Mutex, OnceLock};

use super::{Callback, Listeners, Listening};

/// What must hold for a background job to run. `held_reason` says why it may not right now, or is
/// none when it may; `listen` hears when that answer may have changed, which is what retries a job
/// that was held. `forced` is "Run now": it opens the power checks for one pass and nothing else.
pub trait JobGate: Send + Sync {
    fn held_reason(&self, forced: bool) -> Option<String>;
    fn listen(&self, f: Callback) -> Vec<Listening>;
}

/// How hard background work may push, from the power state the host reports. With "Conserve
/// energy on battery" on, while on the battery or in Low Power Mode, background work runs one job
/// at a time instead of several.
pub struct PowerPolicy {
    state: Mutex<(bool, bool, bool)>,
    listeners: Arc<Listeners>,
}

impl PowerPolicy {
    pub fn new() -> Arc<PowerPolicy> {
        Arc::new(PowerPolicy { state: Mutex::new((false, false, false)), listeners: Listeners::new() })
    }

    /// The one the app uses; never conserves until the host reports a power state.
    pub fn instance() -> Arc<PowerPolicy> {
        static INSTANCE: OnceLock<Arc<PowerPolicy>> = OnceLock::new();
        INSTANCE.get_or_init(PowerPolicy::new).clone()
    }

    /// The power state now: on the battery, and in Low Power Mode.
    pub fn set(&self, on_battery: bool, low_power: bool) {
        self.update(|s| {
            s.0 = on_battery;
            s.1 = low_power;
        });
    }

    /// The "Conserve energy on battery" setting.
    pub fn set_conserve_setting(&self, on: bool) {
        self.update(|s| s.2 = on);
    }

    fn update(&self, change: impl FnOnce(&mut (bool, bool, bool))) {
        let (before, after) = {
            let mut s = self.state.lock().unwrap();
            let before = *s;
            change(&mut s);
            (before, *s)
        };
        if before == after {
            return;
        }
        let conserving = after.2 && (after.0 || after.1);
        if conserving != (before.2 && (before.0 || before.1)) {
            log::info!("{}", if conserving { format!("conserving energy (on battery: {}, low power mode: {}): background work runs one job at a time", after.0, after.1) } else { "no longer conserving energy".into() });
        }
        bunkerli_core::power::set_conserve(conserving);
        self.listeners.notify();
    }

    pub fn on_battery(&self) -> bool {
        self.state.lock().unwrap().0
    }

    pub fn low_power_mode(&self) -> bool {
        self.state.lock().unwrap().1
    }

    pub fn conserving(&self) -> bool {
        let s = *self.state.lock().unwrap();
        s.2 && (s.0 || s.1)
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }
}

/// Not in Low Power Mode, and, when `require_charger` says so, not on the battery. Made with
/// [PowerGate::when_conserving], it holds only while "Conserve energy on battery" is on.
pub struct PowerGate {
    power: Arc<PowerPolicy>,
    require_charger: Arc<dyn Fn() -> bool + Send + Sync>,
    only_when_conserving: bool,
}

impl PowerGate {
    pub fn new(power: Arc<PowerPolicy>, require_charger: Arc<dyn Fn() -> bool + Send + Sync>) -> Arc<PowerGate> {
        Arc::new(PowerGate { power, require_charger, only_when_conserving: false })
    }

    /// Held on the battery or in Low Power Mode, but only while conserving energy.
    pub fn when_conserving(power: Arc<PowerPolicy>) -> Arc<PowerGate> {
        Arc::new(PowerGate { power, require_charger: Arc::new(|| true), only_when_conserving: true })
    }
}

impl JobGate for PowerGate {
    fn held_reason(&self, forced: bool) -> Option<String> {
        if forced || (self.only_when_conserving && !self.power.conserving()) {
            return None;
        }
        if self.power.low_power_mode() {
            return Some("Waiting for Low Power Mode to end".into());
        }
        if (self.require_charger)() && self.power.on_battery() {
            return Some("Waiting for the charger".into());
        }
        None
    }

    fn listen(&self, f: Callback) -> Vec<Listening> {
        vec![self.power.listen(f)]
    }
}

/// A switch the user owns (enabled, paused). Call `notify_changed` when it moves.
pub struct SettingGate {
    enabled: Arc<dyn Fn() -> bool + Send + Sync>,
    off_reason: String,
    listeners: Arc<Listeners>,
}

impl SettingGate {
    pub fn new(enabled: Arc<dyn Fn() -> bool + Send + Sync>) -> Arc<SettingGate> {
        SettingGate::with_reason(enabled, "Off")
    }

    pub fn with_reason(enabled: Arc<dyn Fn() -> bool + Send + Sync>, off_reason: &str) -> Arc<SettingGate> {
        Arc::new(SettingGate { enabled, off_reason: off_reason.into(), listeners: Listeners::new() })
    }

    pub fn notify_changed(&self) {
        self.listeners.notify();
    }
}

impl JobGate for SettingGate {
    fn held_reason(&self, _forced: bool) -> Option<String> {
        if (self.enabled)() { None } else { Some(self.off_reason.clone()) }
    }

    fn listen(&self, f: Callback) -> Vec<Listening> {
        vec![self.listeners.add(f)]
    }
}

/// All of `gates` must be open; the reason is the first one that is not.
pub struct AllGates(pub Vec<Arc<dyn JobGate>>);

impl JobGate for AllGates {
    fn held_reason(&self, forced: bool) -> Option<String> {
        self.0.iter().find_map(|g| g.held_reason(forced))
    }

    fn listen(&self, f: Callback) -> Vec<Listening> {
        self.0.iter().flat_map(|g| g.listen(f.clone())).collect()
    }
}

/// This device is not sending changes to the vault. A job behind it starts once what is being
/// sent has landed, so it does not compete with an import or a backup. Meant as a start gate: it
/// is not asked again once the job runs. Offline, paused and failed syncs do not hold it, since
/// they may never end. Run now opens it.
pub struct SyncIdleGate {
    sending: Mutex<bool>,
    listeners: Arc<Listeners>,
}

impl SyncIdleGate {
    pub fn new(sending: bool) -> Arc<SyncIdleGate> {
        Arc::new(SyncIdleGate { sending: Mutex::new(sending), listeners: Listeners::new() })
    }

    pub fn is_sending(&self) -> bool {
        *self.sending.lock().unwrap()
    }

    /// Whether the sync is sending this device's changes now.
    pub fn set_sending(&self, sending: bool) {
        {
            let mut s = self.sending.lock().unwrap();
            if *s == sending {
                return;
            }
            *s = sending;
        }
        self.listeners.notify();
    }
}

impl JobGate for SyncIdleGate {
    fn held_reason(&self, forced: bool) -> Option<String> {
        (!forced && *self.sending.lock().unwrap()).then(|| "Waiting for your changes to finish syncing".into())
    }

    fn listen(&self, f: Callback) -> Vec<Listening> {
        vec![self.listeners.add(f)]
    }
}

/// Whether this device has the vault's latest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatchUp {
    Current,
    Applying,
    Unknown,
}

/// This device has the vault's latest. A job that compares what is on the device with what the
/// vault holds (backing photos up) must not run before that is true. Run now does not open it.
pub struct DeviceCaughtUpGate {
    state: Mutex<(CatchUp, Option<(u64, u64)>)>,
    listeners: Arc<Listeners>,
}

impl DeviceCaughtUpGate {
    pub fn new(state: CatchUp) -> Arc<DeviceCaughtUpGate> {
        Arc::new(DeviceCaughtUpGate { state: Mutex::new((state, None)), listeners: Listeners::new() })
    }

    pub fn state(&self) -> CatchUp {
        self.state.lock().unwrap().0
    }

    /// While applying: how many of the server's new commits this pass has taken in, of how many,
    /// when it takes them one at a time ([`crate::sync::SyncEngine`]).
    pub fn progress(&self) -> Option<(u64, u64)> {
        let s = self.state.lock().unwrap();
        if s.0 == CatchUp::Applying { s.1 } else { None }
    }

    /// Leaving `Applying` forgets the progress.
    pub fn set(&self, state: CatchUp) {
        {
            let mut s = self.state.lock().unwrap();
            if s.0 == state {
                return;
            }
            *s = (state, None);
        }
        self.listeners.notify();
    }

    pub fn set_progress(&self, done: u64, total: u64) {
        {
            let mut s = self.state.lock().unwrap();
            if s.0 != CatchUp::Applying || s.1 == Some((done, total)) {
                return;
            }
            s.1 = Some((done, total));
        }
        self.listeners.notify();
    }

    /// Calls `f` whenever the state or the progress changes.
    pub fn watch(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }
}

impl JobGate for DeviceCaughtUpGate {
    fn held_reason(&self, _forced: bool) -> Option<String> {
        match self.state.lock().unwrap().0 {
            CatchUp::Current => None,
            CatchUp::Applying => Some("Catching up with your vault".into()),
            CatchUp::Unknown => Some("Waiting to check your vault".into()),
        }
    }

    fn listen(&self, f: Callback) -> Vec<Listening> {
        vec![self.listeners.add(f)]
    }
}

/// What the host reports about the route out: on a hotspot (macOS) or on cellular (elsewhere).
/// `wake` says the network came back or the device woke, so a job that failed for want of a
/// connection is tried again.
pub struct NetworkPolicy {
    state: Mutex<(bool, bool)>,
    listeners: Arc<Listeners>,
}

impl NetworkPolicy {
    pub fn new() -> Arc<NetworkPolicy> {
        Arc::new(NetworkPolicy { state: Mutex::new((false, false)), listeners: Listeners::new() })
    }

    /// The one the app uses; assumes an unmetered network until the host reports otherwise.
    pub fn instance() -> Arc<NetworkPolicy> {
        static INSTANCE: OnceLock<Arc<NetworkPolicy>> = OnceLock::new();
        INSTANCE.get_or_init(NetworkPolicy::new).clone()
    }

    pub fn set(&self, on_hotspot: bool, on_cellular: bool) {
        {
            let mut s = self.state.lock().unwrap();
            if *s == (on_hotspot, on_cellular) {
                return;
            }
            *s = (on_hotspot, on_cellular);
        }
        log::info!("network: hotspot {on_hotspot}, cellular {on_cellular}");
        self.listeners.notify();
    }

    pub fn wake(&self) {
        self.listeners.notify();
    }

    pub fn on_hotspot(&self) -> bool {
        self.state.lock().unwrap().0
    }

    pub fn on_cellular(&self) -> bool {
        self.state.lock().unwrap().1
    }

    pub fn listen(&self, f: Callback) -> Listening {
        self.listeners.add(f)
    }
}

/// The network checks of a job that talks to a server (`NetworkGate`): not while "Pause sync on
/// hotspots" is on and the Mac is on one, and, when `wifi_only`, not while "Upload only on Wi-Fi"
/// is on and the route out is cellular. Run now does not open it.
pub struct NetworkGate {
    network: Arc<NetworkPolicy>,
    settings: Arc<crate::settings::SettingsFile<crate::settings::LocalDeviceSettings>>,
    wifi_only: bool,
    listeners: Arc<Listeners>,
}

impl NetworkGate {
    pub fn new(network: Arc<NetworkPolicy>, settings: Arc<crate::settings::SettingsFile<crate::settings::LocalDeviceSettings>>, wifi_only: bool) -> Arc<NetworkGate> {
        let listeners = Listeners::new();
        let changed = listeners.clone();
        settings.add_listener(move || changed.notify());
        Arc::new(NetworkGate { network, settings, wifi_only, listeners })
    }
}

impl JobGate for NetworkGate {
    fn held_reason(&self, _forced: bool) -> Option<String> {
        let settings = self.settings.value();
        if settings.pause_sync_on_hotspot && self.network.on_hotspot() {
            return Some("Paused on hotspot".into());
        }
        if self.wifi_only && settings.upload_only_on_wifi && self.network.on_cellular() {
            return Some("Waiting for Wi-Fi".into());
        }
        None
    }

    fn listen(&self, f: Callback) -> Vec<Listening> {
        vec![self.listeners.add(f.clone()), self.network.listen(f)]
    }
}
