//! Runs every control on its own thread (WMI, DDC/CI and radios can take
//! tens of milliseconds) and reports the state back as `AppEvent::Controls`.
//! It only exists while the Quick Controls tab is open.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use super::audio::{Audio, Output, set_default_output};
use super::display::Display;
use super::radios::{Kind, Radios};
use super::access::{self, AccessItem, AccessState};
use super::bluetooth::{self, BtDevice};
use super::project::{self, ProjectMode};
use super::wifi::{NEEDS_PASSWORD, Wifi, WifiNet};
use super::{network, nightlight, radios, system};
use crate::events::{AppEvent, EventSender};
use crate::log;
use crate::support::Support;
use crate::taskmgr::sys::ProcReader;

#[derive(Clone, Debug, PartialEq)]
pub enum ControlAction {
    Volume(f32),
    SpeakerMute(bool),
    OutputDevice(String),
    MicMute(bool),
    Brightness(f32),
    Wifi(bool),
    Bluetooth(bool),
    Airplane(bool),
    NightLight(bool),
    Hotspot(bool),
    Nearby(bool),
    EnergySaver(bool),
    LiveCaptions(bool),
    /// Open a Windows page or flyout.
    Open(&'static str),
    /// Press a shortcut (Win+K cast, Win+P project).
    Keys(&'static [u16]),
    /// The Wi-Fi or Bluetooth list opened (it's kept fresh) or closed.
    Detail(Option<DetailKind>),
    Rescan,
    WifiConnect(WifiNet),
    WifiDisconnect,
    /// Connect (true) or disconnect a paired headphone/speaker by address.
    BtConnect(String, bool),
    Access(AccessItem, bool),
    Project(ProjectMode),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DetailKind {
    Wifi,
    Bluetooth,
    Accessibility,
    Project,
    Cast,
}

/// Everything the tab shows. `None` means the PC doesn't have that control.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlsState {
    pub volume: Option<(f32, bool)>,
    pub outputs: Vec<Output>,
    pub mic_muted: Option<bool>,
    pub brightness: Option<f32>,
    pub wifi: Option<bool>,
    pub wifi_name: Option<String>,
    pub bluetooth: Option<bool>,
    pub airplane: Option<bool>,
    pub energy_saver: Option<bool>,
    pub live_captions: bool,
    pub night_light: Option<bool>,
    pub hotspot: Option<bool>,
    pub nearby: Option<bool>,
    /// (percent, charging); None on a PC without a battery.
    pub battery: Option<(u8, bool)>,
    /// The open list's rows (empty while no list is open).
    pub networks: Vec<WifiNet>,
    pub bt_devices: Vec<BtDevice>,
    pub access: AccessState,
    pub project: Option<ProjectMode>,
    pub cast_targets: Vec<String>,
    /// The open list has been read at least once.
    pub list_ready: bool,
    /// Set when the last action could not be done.
    pub error: Option<String>,
}

/// Drops all but the newest of each slider value, so a fast drag applies
/// only the latest position.
pub fn coalesce(actions: Vec<ControlAction>) -> Vec<ControlAction> {
    let mut out: Vec<ControlAction> = Vec::new();
    for a in actions {
        let same = |b: &ControlAction| {
            matches!((&a, b), (ControlAction::Volume(_), ControlAction::Volume(_)) | (ControlAction::Brightness(_), ControlAction::Brightness(_)))
        };
        out.retain(|b| !same(b));
        out.push(a);
    }
    out
}

/// While the tab is open, state is re-read this often so changes made
/// elsewhere (the keyboard, Windows quick settings) show up.
const REFRESH_MS: u64 = 2000;
/// An open Wi-Fi list rescans this often (a scan takes a few seconds).
const RESCAN_SECS: u64 = 10;

pub struct Service {
    cmd: Sender<ControlAction>,
}

impl Service {
    pub fn start(tx: EventSender) -> Service {
        let (cmd, rx) = channel();
        let spawned = std::thread::Builder::new().name("controls".into()).spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            run(&tx, &rx);
        });
        if let Err(e) = spawned {
            log::debug(&format!("controls thread failed to start: {e}"));
        }
        Service { cmd }
    }

    pub fn act(&self, a: ControlAction) {
        let _ = self.cmd.send(a);
    }
}

struct Devices {
    audio: Option<Audio>,
    display: Display,
    radios: Radios,
    procs: ProcReader,
    brightness: Option<f32>,
    detail: Option<DetailKind>,
    wifi: Option<Wifi>,
    last_scan: Option<std::time::Instant>,
    networks: Vec<WifiNet>,
    bt: Vec<BtDevice>,
    access: AccessState,
    project: Option<ProjectMode>,
    cast: Vec<String>,
    list_ready: bool,
    /// Why the open page's list couldn't be read (e.g. location is off).
    list_error: Option<String>,
}

impl Devices {
    fn wifi(&mut self) -> Option<&Wifi> {
        if self.wifi.is_none() {
            self.wifi = Wifi::open();
        }
        self.wifi.as_ref()
    }

    /// Re-reads the open list; `force` rescans Wi-Fi now.
    fn refresh_list(&mut self, force: bool) {
        match self.detail {
            Some(DetailKind::Wifi) => {
                let due = force || self.last_scan.is_none_or(|t| t.elapsed().as_secs() >= RESCAN_SECS);
                if due {
                    self.last_scan = Some(std::time::Instant::now());
                    if let Some(w) = self.wifi() {
                        w.scan();
                    }
                }
                match self.wifi().map(Wifi::networks) {
                    Some(Ok(n)) => {
                        self.networks = n;
                        self.list_error = None;
                    }
                    Some(Err(e)) => {
                        self.networks.clear();
                        self.list_error = Some(e);
                    }
                    None => self.networks.clear(),
                }
                self.list_ready = true;
            }
            Some(DetailKind::Bluetooth) => {
                self.bt = bluetooth::devices();
                self.list_ready = true;
            }
            Some(DetailKind::Accessibility) => {
                self.access = access::read(&mut self.procs);
                self.list_ready = true;
            }
            Some(DetailKind::Project) => {
                self.project = project::current();
                self.list_ready = true;
            }
            Some(DetailKind::Cast) => {
                self.cast = network::cast_targets();
                self.list_ready = true;
            }
            None => {}
        }
    }
}

/// Runs until the panel drops its `Service` (the channel disconnects).
fn run(tx: &EventSender, rx: &Receiver<ControlAction>) {
    let mut d = Devices {
        audio: Audio::new().ok(),
        display: Display::new(),
        radios: Radios::new(),
        procs: ProcReader::default(),
        brightness: None,
        detail: None,
        wifi: None,
        last_scan: None,
        networks: Vec::new(),
        bt: Vec::new(),
        access: AccessState::default(),
        project: None,
        cast: Vec::new(),
        list_ready: false,
        list_error: None,
    };
    d.brightness = d.display.brightness();
    let mut last = read(&mut d, None);
    tx.send(AppEvent::Controls(last.clone()));
    loop {
        let first = match rx.recv_timeout(Duration::from_millis(REFRESH_MS)) {
            Ok(a) => a,
            Err(RecvTimeoutError::Disconnected) => return,
            Err(RecvTimeoutError::Timeout) => {
                d.brightness = d.display.brightness().or(d.brightness);
                d.refresh_list(false);
                let now = read(&mut d, None);
                if now != last {
                    tx.send(AppEvent::Controls(now.clone()));
                    last = now;
                }
                continue;
            }
        };
        let mut batch = vec![first];
        batch.extend(rx.try_iter());
        let mut error = None;
        for a in coalesce(batch) {
            if let Err(e) = apply(&mut d, &a) {
                log::debug(&format!("control {a:?} failed: {e}"));
                error = Some(e);
            }
        }
        last = read(&mut d, error);
        tx.send(AppEvent::Controls(last.clone()));
    }
}

/// The page with the same switch, for what Windows offers apps no way to
/// change: the Store takes only apps that keep to the official ways.
fn page_for(a: &ControlAction) -> Option<&'static str> {
    Some(match a {
        ControlAction::NightLight(_) => "ms-settings:nightlight",
        ControlAction::Nearby(_) => "ms-settings:crossdevice",
        ControlAction::EnergySaver(_) => "ms-settings:powersleep",
        ControlAction::Airplane(_) => "ms-settings:network-airplanemode",
        ControlAction::Access(AccessItem::MonoAudio, _) => "ms-settings:easeofaccess-audio",
        _ => return None,
    })
}

fn apply(d: &mut Devices, a: &ControlAction) -> Result<(), String> {
    if crate::store::STORE
        && let Some(page) = page_for(a)
    {
        system::open(page);
        return Ok(());
    }
    let audio = || d.audio.as_ref().ok_or_else(|| "No sound device".to_string());
    let win = |r: windows::core::Result<()>| r.map_err(|e| e.message().to_string());
    match a {
        ControlAction::Volume(v) => win(audio()?.set_volume(*v)),
        ControlAction::SpeakerMute(m) => win(audio()?.set_speaker_mute(*m)),
        ControlAction::MicMute(m) => win(audio()?.set_mic_mute(*m)),
        ControlAction::OutputDevice(id) => match set_default_output(id) {
            Support::Available(()) => Ok(()),
            Support::Unsupported(m) => Err(m),
        },
        ControlAction::Brightness(v) => {
            if d.display.set_brightness(*v) {
                d.brightness = Some(*v);
                Ok(())
            } else {
                Err("Brightness can't be changed on this screen".into())
            }
        }
        ControlAction::Wifi(on) => win(d.radios.set(Kind::Wifi, *on)),
        ControlAction::Bluetooth(on) => win(d.radios.set(Kind::Bluetooth, *on)),
        ControlAction::Airplane(on) => win(radios::set_airplane(*on)),
        ControlAction::NightLight(on) => nightlight::set(*on),
        ControlAction::Hotspot(on) => network::set_hotspot(*on),
        ControlAction::Nearby(on) => system::set_nearby(*on),
        ControlAction::EnergySaver(on) => set_energy_saver(*on),
        ControlAction::LiveCaptions(on) => {
            system::set_live_captions(*on, &mut d.procs);
            Ok(())
        }
        ControlAction::Open(target) => {
            system::open(target);
            Ok(())
        }
        ControlAction::Keys(keys) => {
            system::send_keys(keys);
            Ok(())
        }
        ControlAction::Detail(kind) => {
            d.detail = *kind;
            d.list_error = None;
            d.networks.clear();
            d.bt.clear();
            d.list_ready = false;
            d.last_scan = None;
            d.refresh_list(true);
            Ok(())
        }
        ControlAction::Rescan => {
            d.refresh_list(true);
            Ok(())
        }
        ControlAction::WifiConnect(net) => {
            let r = d.wifi().ok_or_else(|| "No Wi-Fi adapter".to_string())?.connect(net);
            if matches!(&r, Err(e) if e == NEEDS_PASSWORD) {
                system::open("ms-availablenetworks:");
            }
            d.refresh_list(false);
            r
        }
        ControlAction::WifiDisconnect => {
            if let Some(w) = d.wifi() {
                w.disconnect();
            }
            d.refresh_list(false);
            Ok(())
        }
        ControlAction::BtConnect(address, on) => {
            let r = bluetooth::set_connected(address, *on);
            d.refresh_list(false);
            r
        }
        ControlAction::Access(item, on) => {
            let r = access::set(*item, *on, &mut d.procs);
            // Apps take a moment to start or close.
            std::thread::sleep(Duration::from_millis(400));
            d.refresh_list(false);
            r
        }
        ControlAction::Project(m) => {
            let r = project::set(*m);
            d.refresh_list(false);
            r
        }
    }
}

fn set_energy_saver(on: bool) -> Result<(), String> {
    system::set_energy_saver(on)?;
    // Windows applies it a moment later.
    for _ in 0..10 {
        if system::energy_saver() == Some(on) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(150));
    }
    Err(if on { "Windows didn't turn Energy saver on" } else { "Windows kept Energy saver on" }.into())
}

fn read(d: &mut Devices, error: Option<String>) -> ControlsState {
    let (wifi, bluetooth) = d.radios.states();
    ControlsState {
        volume: d.audio.as_ref().and_then(|a| a.volume()),
        outputs: d.audio.as_ref().map(|a| a.list_outputs()).unwrap_or_default(),
        mic_muted: d.audio.as_ref().and_then(|a| a.mic_muted()),
        brightness: d.brightness,
        wifi,
        wifi_name: wifi.filter(|on| *on).and_then(|_| network::wifi_name()),
        bluetooth,
        airplane: radios::airplane(),
        energy_saver: system::energy_saver(),
        live_captions: system::live_captions(&mut d.procs),
        night_light: nightlight::read(),
        hotspot: network::hotspot(),
        nearby: system::nearby(),
        battery: system::battery(),
        networks: d.networks.clone(),
        bt_devices: d.bt.clone(),
        access: d.access.clone(),
        project: d.project,
        cast_targets: d.cast.clone(),
        list_ready: d.list_ready,
        error: error.or_else(|| d.list_error.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stores_copy_leaves_hidden_switches_to_windows_settings() {
        for on in [true, false] {
            assert_eq!(page_for(&ControlAction::NightLight(on)), Some("ms-settings:nightlight"));
            assert!(page_for(&ControlAction::Access(AccessItem::MonoAudio, on)).is_some());
            assert_eq!(page_for(&ControlAction::Wifi(on)), None);
            assert_eq!(page_for(&ControlAction::Access(AccessItem::StickyKeys, on)), None);
        }
    }

    #[test]
    fn a_fast_drag_applies_only_the_last_value() {
        let got = coalesce(vec![
            ControlAction::Volume(0.1),
            ControlAction::MicMute(true),
            ControlAction::Volume(0.4),
            ControlAction::Brightness(0.2),
            ControlAction::Brightness(0.9),
        ]);
        assert_eq!(got, [ControlAction::MicMute(true), ControlAction::Volume(0.4), ControlAction::Brightness(0.9)]);
    }
}
