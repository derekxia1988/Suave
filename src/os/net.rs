//! The connection to the world, Wi-Fi networks and Bluetooth devices.
use super::sound::{lock, Nudge};
use super::Post;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, IInspectable, Interface, GUID, HSTRING, PCWSTR};
use windows::Devices::Bluetooth::{BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationCollection, DeviceInformationKind};
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Foundation::{IReference, TypedEventHandler};
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler};
use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, HANDLE};
use windows::Win32::NetworkManagement::WiFi::*;
use windows::Win32::System::LibraryLoader::{LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};
use windows_collections::{IIterable, IMapView};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Network {
    pub name: String,
    /// 0 to 1.
    pub signal: f32,
    pub secure: bool,
    /// Windows has joined it before and knows how.
    pub known: bool,
    pub connected: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gadget {
    pub name: String,
    pub connected: bool,
    /// 0 to 100, where the device tells.
    pub battery: Option<u8>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    pub online: bool,
    /// Name of the connection as Windows shows it.
    pub name: String,
    pub wireless: bool,
    /// 0 to 4.
    pub bars: u8,
    /// Is the radio on? None: there is none.
    pub wifi: Option<bool>,
    pub bluetooth: Option<bool>,
    /// Strongest first, the connected one before all others, every name once.
    pub networks: Vec<Network>,
    /// Windows does not tell the networks without the permission for the location.
    pub blocked: bool,
    /// The one that could not be joined.
    pub failed: Option<String>,
    /// Paired ones, connected first.
    pub gadgets: Vec<Gadget>,
}
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Look,
    /// Somebody looks at the lists: search for networks, and keep them fresh until told otherwise.
    Watch(bool),
    Wifi(bool),
    Bluetooth(bool),
    /// Join a network that is known or open. Passwords are never handled here.
    Join(String),
    Leave,
}
/// Runs until the sender is dropped; posts the whole state whenever it has changed. Wakes up for changes of the network
/// (NetworkInformation) and of the radios, not by a clock, except while watched (every 5 seconds). No Wi-Fi hardware, a stopped
/// WLAN service, or no Bluetooth are normal cases, not errors.
pub fn start(post: Post<Net>) -> Sender<Cmd> {
    let (tx, rx) = channel();
    super::spawn("net", move || run(rx, post));
    tx
}

// ---- What the callbacks leave behind ----

/// How a try to join ended: the network and the reason Windows gives, 0 for success.
type Outcome = (String, u32);

struct Heard {
    nudge: Nudge,
    /// A radio was switched, and with it the devices that hang on it.
    switched: AtomicBool,
    outcomes: Mutex<Vec<Outcome>>,
    /// The number of the question and, unless it failed, the answer.
    gadgets: Mutex<Option<(u32, Option<Vec<Gadget>>)>>,
}

// ---- Wi-Fi ----

/// One entry of the list as Windows gives it; a network is usually in it more than once.
#[derive(Clone, Debug, Default)]
struct Seen {
    interface: u128,
    ssid: Vec<u8>,
    kind: DOT11_BSS_TYPE,
    /// 0 to 100.
    signal: u32,
    secure: bool,
    connected: bool,
    /// Empty when Windows has no way of its own to join it.
    profile: String,
}
impl Seen {
    fn name(&self) -> String {
        String::from_utf8_lossy(&self.ssid).into_owned()
    }
}
/// Every name once, the connected one first and then the strongest. Hidden networks have no name and are left out.
fn networks(seen: &[Seen]) -> Vec<Network> {
    let mut all: Vec<Network> = vec![];
    for s in seen {
        let name = s.name();
        if name.trim_matches('\0').is_empty() {
            continue;
        }
        let one = Network { name, signal: s.signal.min(100) as f32 / 100.0, secure: s.secure, known: !s.profile.is_empty(), connected: s.connected };
        match all.iter_mut().find(|n| n.name == one.name) {
            Some(n) => {
                n.signal = n.signal.max(one.signal);
                n.secure |= one.secure;
                n.known |= one.known;
                n.connected |= one.connected;
            }
            None => all.push(one),
        }
    }
    all.sort_by(|a, b| b.connected.cmp(&a.connected).then(b.signal.total_cmp(&a.signal)).then_with(|| a.name.cmp(&b.name)));
    all
}
/// The entry to join a network by: one that Windows knows, else an open one.
fn way_in<'a>(seen: &'a [Seen], name: &str) -> Option<&'a Seen> {
    let mine = || seen.iter().filter(move |s| s.name() == name);
    mine().filter(|s| !s.profile.is_empty()).max_by_key(|s| s.signal).or_else(|| mine().filter(|s| !s.secure).max_by_key(|s| s.signal))
}
fn ssid(s: &DOT11_SSID) -> &[u8] {
    &s.ucSSID[..(s.uSSIDLength as usize).min(s.ucSSID.len())]
}

unsafe extern "system" fn notified(data: *mut L2_NOTIFICATION_DATA, context: *mut c_void) {
    // The context is the `Heard` of the hub, which closes the handle before it lets go of it.
    let (Some(data), Some(heard)) = (unsafe { data.as_ref() }, unsafe { (context as *const Heard).as_ref() }) else { return };
    if data.NotificationSource != WLAN_NOTIFICATION_SOURCE_ACM {
        return;
    }
    let complete = data.NotificationCode == wlan_notification_acm_connection_complete.0 as u32;
    if complete && !data.pData.is_null() && data.dwDataSize as usize >= size_of::<WLAN_CONNECTION_NOTIFICATION_DATA>() - 2 {
        let c = unsafe { &*(data.pData as *const WLAN_CONNECTION_NOTIFICATION_DATA) };
        lock(&heard.outcomes).push((String::from_utf8_lossy(ssid(&c.dot11Ssid)).into_owned(), c.wlanReasonCode));
    }
    heard.nudge.now();
}

/// A line to the WLAN service, open only while somebody needs it.
struct Wlan(HANDLE);
impl Wlan {
    fn open(heard: &Arc<Heard>) -> Option<Wlan> {
        // Some servers do not have it, and calling a function of a library that is not there ends the program.
        if unsafe { LoadLibraryExW(w!("wlanapi.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }.is_err() {
            return None;
        }
        let (mut version, mut handle) = (0, HANDLE::default());
        // Fails where the service is stopped.
        if unsafe { WlanOpenHandle(2, None, &mut version, &mut handle) } != 0 {
            return None;
        }
        let context = Arc::as_ptr(heard) as *const c_void;
        unsafe { WlanRegisterNotification(handle, WLAN_NOTIFICATION_SOURCE_ACM, false, Some(notified), Some(context), None, None) };
        Some(Wlan(handle))
    }
    fn interfaces(&self) -> Vec<GUID> {
        let mut list = std::ptr::null_mut::<WLAN_INTERFACE_INFO_LIST>();
        if unsafe { WlanEnumInterfaces(self.0, None, &mut list) } != 0 || list.is_null() {
            return vec![];
        }
        unsafe {
            let first = std::ptr::addr_of!((*list).InterfaceInfo) as *const WLAN_INTERFACE_INFO;
            let all = std::slice::from_raw_parts(first, (*list).dwNumberOfItems as usize).iter().map(|i| i.InterfaceGuid).collect();
            WlanFreeMemory(list as _);
            all
        }
    }
    /// The networks in reach of all adapters, and whether Windows refused to tell.
    fn look(&self) -> (Vec<Seen>, bool) {
        let (mut seen, mut refused) = (vec![], false);
        for interface in self.interfaces() {
            let mut list = std::ptr::null_mut::<WLAN_AVAILABLE_NETWORK_LIST>();
            let code = unsafe { WlanGetAvailableNetworkList(self.0, &interface, 0, None, &mut list) };
            refused |= code == ERROR_ACCESS_DENIED.0;
            if code != 0 || list.is_null() {
                continue;
            }
            unsafe {
                let first = std::ptr::addr_of!((*list).Network) as *const WLAN_AVAILABLE_NETWORK;
                for n in std::slice::from_raw_parts(first, (*list).dwNumberOfItems as usize) {
                    let has = n.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE != 0;
                    seen.push(Seen {
                        interface: interface.to_u128(),
                        ssid: ssid(&n.dot11Ssid).to_vec(),
                        kind: n.dot11BssType,
                        signal: n.wlanSignalQuality,
                        secure: n.bSecurityEnabled.as_bool(),
                        connected: n.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED != 0,
                        profile: if has { super::text(&n.strProfileName) } else { String::new() },
                    });
                }
                WlanFreeMemory(list as _);
            }
        }
        (seen, refused)
    }
    fn scan(&self) {
        for interface in self.interfaces() {
            unsafe { WlanScan(self.0, &interface, None, None, None) };
        }
    }
    fn connect(&self, to: &Seen) -> bool {
        let profile: Vec<u16> = to.profile.encode_utf16().chain([0]).collect();
        let mut name = DOT11_SSID { uSSIDLength: to.ssid.len().min(32) as u32, ..Default::default() };
        name.ucSSID[..name.uSSIDLength as usize].copy_from_slice(&to.ssid[..name.uSSIDLength as usize]);
        let known = !to.profile.is_empty();
        let wish = WLAN_CONNECTION_PARAMETERS {
            wlanConnectionMode: if known { wlan_connection_mode_profile } else { wlan_connection_mode_discovery_unsecure },
            strProfile: if known { PCWSTR(profile.as_ptr()) } else { PCWSTR::null() },
            pDot11Ssid: if known { std::ptr::null_mut() } else { &mut name },
            pDesiredBssidList: std::ptr::null_mut(),
            dot11BssType: to.kind,
            dwFlags: 0,
        };
        unsafe { WlanConnect(self.0, &GUID::from_u128(to.interface), &wish, None) == 0 }
    }
    fn disconnect(&self) {
        for interface in self.interfaces() {
            unsafe { WlanDisconnect(self.0, &interface, None) };
        }
    }
}
impl Drop for Wlan {
    fn drop(&mut self) {
        // Closing ends the notifications as well, after the ones under way.
        unsafe { WlanCloseHandle(self.0, None) };
    }
}

// ---- Bluetooth devices ----

/// One sight of a paired device. One that speaks both kinds of Bluetooth is seen twice.
struct Part {
    /// What Windows groups the parts of one thing by.
    thing: Option<u128>,
    name: String,
    connected: bool,
}
/// Connected ones first, then by name; `charge` says how full the thing with that number is.
fn gadgets(parts: Vec<Part>, charge: &[(u128, u8)]) -> Vec<Gadget> {
    let mut all: Vec<Part> = vec![];
    for p in parts {
        let same = |a: &Part| match (a.thing, p.thing) {
            (Some(x), Some(y)) => x == y,
            _ => a.name == p.name,
        };
        match all.iter_mut().find(|a| same(a)) {
            Some(a) => {
                a.connected |= p.connected;
                if a.name.is_empty() {
                    a.name = p.name;
                }
            }
            None => all.push(p),
        }
    }
    let mut all: Vec<Gadget> = all
        .into_iter()
        .filter(|p| !p.name.is_empty())
        .map(|p| {
            // What Windows remembers of a device that is away says nothing about it now.
            let full = charge.iter().filter(|c| p.connected && Some(c.0) == p.thing).map(|c| c.1.min(100)).min();
            Gadget { name: p.name, connected: p.connected, battery: full }
        })
        .collect();
    all.sort_by(|a, b| b.connected.cmp(&a.connected).then_with(|| (a.name.to_lowercase(), &a.name).cmp(&(b.name.to_lowercase(), &b.name))));
    all
}
/// What has been found so far. It is delivered when dropped, at the end of the chain of questions or wherever that breaks, so
/// that there is an end to waiting either way.
struct Bag {
    heard: Arc<Heard>,
    number: u32,
    parts: Vec<Part>,
    charge: Vec<(u128, u8)>,
    answered: bool,
}
impl Drop for Bag {
    fn drop(&mut self) {
        let found = self.answered.then(|| gadgets(std::mem::take(&mut self.parts), &self.charge));
        *lock(&self.heard.gadgets) = Some((self.number, found));
        self.heard.nudge.now();
    }
}
const CONNECTED: &str = "System.Devices.Aep.IsConnected";
const AEP_THING: &str = "System.Devices.Aep.ContainerId";
const THING: &str = "System.Devices.ContainerId";
/// The battery level that Windows keeps for Bluetooth devices, headsets as well as mice; it has no name.
const CHARGE: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";

fn property<T: windows::core::RuntimeType + 'static>(of: &IMapView<HSTRING, IInspectable>, name: &str) -> Option<T> {
    of.Lookup(&HSTRING::from(name)).ok()?.cast::<IReference<T>>().ok()?.Value().ok()
}
/// Ask for the devices that match and hand them to `then`, on a thread of Windows' own.
fn find(filter: &HSTRING, wanted: [&str; 2], kind: DeviceInformationKind, bag: Bag, then: impl FnOnce(DeviceInformationCollection, Bag) + Send + 'static) {
    let wanted: IIterable<HSTRING> = wanted.map(HSTRING::from).to_vec().into();
    let Ok(op) = DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(filter, &wanted, kind) else { return };
    let _ = op.when(move |found| {
        if let Ok(found) = found {
            then(found, bag);
        }
    });
}
fn paired(found: DeviceInformationCollection, bag: &mut Bag) {
    for d in found {
        let Ok(more) = d.Properties() else { continue };
        bag.parts.push(Part {
            thing: property::<GUID>(&more, AEP_THING).map(|g| g.to_u128()),
            name: d.Name().map(|n| n.to_string_lossy()).unwrap_or_default(),
            connected: property(&more, CONNECTED).unwrap_or(false),
        });
    }
    bag.answered = true;
}
fn charged(found: DeviceInformationCollection, bag: &mut Bag) {
    for d in found {
        let Ok(more) = d.Properties() else { continue };
        if let (Some(thing), Some(full)) = (property::<GUID>(&more, THING), property::<u8>(&more, CHARGE)) {
            bag.charge.push((thing.to_u128(), full));
        }
    }
}
/// First the classic devices, then those of low energy, then how full their batteries are.
fn ask_gadgets(bag: Bag) {
    let (Ok(classic), Ok(low)) = (BluetoothDevice::GetDeviceSelectorFromPairingState(true), BluetoothLEDevice::GetDeviceSelectorFromPairingState(true)) else {
        return;
    };
    let kind = DeviceInformationKind::AssociationEndpoint;
    find(&classic, [CONNECTED, AEP_THING], kind, bag, move |found, mut bag| {
        paired(found, &mut bag);
        find(&low, [CONNECTED, AEP_THING], kind, bag, |found, mut bag| {
            paired(found, &mut bag);
            let filter = HSTRING::from("System.Devices.DeviceInstanceId:~<\"BTH\"");
            find(&filter, [CHARGE, THING], DeviceInformationKind::Device, bag, |found, mut bag| charged(found, &mut bag));
        });
    });
}

// ---- The thread ----

const TICK: Duration = Duration::from_secs(5);
/// Windows says how a join ended; if it never does, this is when we stop waiting.
const PATIENCE: Duration = Duration::from_secs(45);

struct Hub {
    post: Post<Net>,
    posted: Option<Net>,
    now: Net,
    heard: Arc<Heard>,
    status: Option<i64>,
    radios: Vec<(Radio, RadioKind, Option<i64>)>,
    wlan: Option<Wlan>,
    seen: Vec<Seen>,
    watched: bool,
    ticks: u32,
    joining: Option<(String, Instant)>,
    /// The number of the last question for gadgets, when it was put if no answer has come, and whether to ask once more.
    asked: u32,
    awaited: Option<Instant>,
    again: bool,
}
impl Hub {
    fn new(post: Post<Net>, nudge: Nudge) -> Hub {
        let heard = Arc::new(Heard { nudge, switched: AtomicBool::new(false), outcomes: Mutex::default(), gadgets: Mutex::default() });
        let n = heard.nudge.clone();
        let changed = NetworkStatusChangedEventHandler::new(move |_| {
            n.now();
            Ok(())
        });
        let status = NetworkInformation::NetworkStatusChanged(&changed).ok();
        let now = Net::default();
        Hub { post, posted: None, now, heard, status, radios: vec![], wlan: None, seen: vec![], watched: false, ticks: 0, joining: None, asked: 0, awaited: None, again: false }
    }
    fn forget_radios(&mut self) {
        for (radio, _, token) in self.radios.drain(..) {
            if let Some(t) = token {
                let _ = radio.RemoveStateChanged(t);
            }
        }
    }
    /// Which radios there are; adapters come and go.
    fn find_radios(&mut self) {
        let Ok(found) = Radio::GetRadiosAsync().and_then(|op| op.join()) else { return };
        self.forget_radios();
        for radio in found {
            let Ok(kind) = radio.Kind() else { continue };
            if kind != RadioKind::WiFi && kind != RadioKind::Bluetooth {
                continue;
            }
            let heard = self.heard.clone();
            let switched = TypedEventHandler::new(move |_, _| {
                heard.switched.store(true, SeqCst);
                heard.nudge.now();
                Ok(())
            });
            let token = radio.StateChanged(&switched).ok();
            self.radios.push((radio, kind, token));
        }
    }
    fn radio(&self, kind: RadioKind) -> Option<bool> {
        let states = self.radios.iter().filter(|r| r.1 == kind).map(|r| r.0.State().is_ok_and(|s| s == RadioState::On));
        states.reduce(|a, b| a || b)
    }
    fn switch(&self, kind: RadioKind, on: bool) {
        // Says yes without a question to programs like this one.
        let _ = Radio::RequestAccessAsync().and_then(|op| op.join());
        for (radio, k, _) in &self.radios {
            if *k == kind {
                let _ = radio.SetStateAsync(if on { RadioState::On } else { RadioState::Off });
            }
        }
    }
    fn connection(&mut self) {
        let n = &mut self.now;
        let profile = NetworkInformation::GetInternetConnectionProfile().ok();
        n.online = profile.as_ref().and_then(|p| p.GetNetworkConnectivityLevel().ok()) == Some(NetworkConnectivityLevel::InternetAccess);
        n.name = profile.as_ref().and_then(|p| p.ProfileName().ok()).map(|s| s.to_string_lossy()).unwrap_or_default();
        n.wireless = profile.as_ref().is_some_and(|p| p.IsWlanConnectionProfile().unwrap_or(false));
        n.bars = match &profile {
            Some(p) if n.wireless => p.GetSignalBars().and_then(|b| b.Value()).unwrap_or(0).min(4),
            Some(_) => 4,
            None => 0,
        };
    }
    fn gadgets(&mut self) {
        if self.radio(RadioKind::Bluetooth).is_none() {
            // Nothing to ask, and nothing that an old answer may bring back.
            self.now.gadgets.clear();
            (self.asked, self.awaited, self.again) = (self.asked + 1, None, false);
            return;
        }
        // One question at a time, or a slow Bluetooth would collect them; one that never comes back is given up.
        if self.awaited.is_some_and(|t| t.elapsed() < PATIENCE) {
            self.again = true;
            return;
        }
        (self.asked, self.awaited, self.again) = (self.asked + 1, Some(Instant::now()), false);
        ask_gadgets(Bag { heard: self.heard.clone(), number: self.asked, parts: vec![], charge: vec![], answered: false });
    }
    fn line(&mut self) -> Option<&Wlan> {
        if self.wlan.is_none() {
            self.wlan = Wlan::open(&self.heard);
        }
        self.wlan.as_ref()
    }
    fn read_networks(&mut self) {
        let (seen, refused) = self.line().map(Wlan::look).unwrap_or_default();
        self.now.networks = networks(&seen);
        self.now.blocked = refused;
        self.seen = seen;
    }
    fn join(&mut self, name: String) {
        self.now.failed = None;
        // It may be asked for without anybody having looked.
        self.read_networks();
        let started = match (way_in(&self.seen, &name), &self.wlan) {
            (Some(to), Some(wlan)) => wlan.connect(to),
            _ => false,
        };
        if started {
            self.joining = Some((name, Instant::now()));
        } else {
            self.joining = None;
            self.now.failed = Some(name);
        }
    }
    fn apply(&mut self, c: Cmd) {
        match c {
            Cmd::Look => {
                self.find_radios();
                self.gadgets();
                self.read_networks();
            }
            Cmd::Watch(on) => {
                self.watched = on;
                if on {
                    self.ticks = 0;
                    self.find_radios();
                    self.gadgets();
                    if let Some(w) = self.line() {
                        w.scan();
                    }
                    self.read_networks();
                }
            }
            Cmd::Wifi(on) => self.switch(RadioKind::WiFi, on),
            Cmd::Bluetooth(on) => self.switch(RadioKind::Bluetooth, on),
            Cmd::Join(name) => self.join(name),
            Cmd::Leave => {
                self.joining = None;
                if let Some(w) = self.line() {
                    w.disconnect();
                }
            }
        }
    }
    fn tick(&mut self) {
        self.ticks += 1;
        if self.watched {
            // A search disturbs the traffic for a moment, so it is much rarer than the reading of its results.
            if self.ticks.is_multiple_of(4) {
                if let Some(w) = self.line() {
                    w.scan();
                }
            }
            self.gadgets();
        }
    }
    /// Read what may have changed, take in what has arrived, and tell.
    fn refresh(&mut self) {
        let outcomes = std::mem::take(&mut *lock(&self.heard.outcomes));
        for (name, reason) in outcomes {
            if self.joining.as_ref().is_some_and(|j| j.0 == name) {
                self.joining = None;
                self.now.failed = (reason != 0).then_some(name);
            } else if reason == 0 && self.now.failed.as_ref() == Some(&name) {
                self.now.failed = None;
            }
        }
        if self.joining.as_ref().is_some_and(|j| j.1.elapsed() > PATIENCE) {
            self.now.failed = self.joining.take().map(|j| j.0);
        }
        if self.heard.switched.swap(false, SeqCst) {
            self.gadgets();
        }
        self.connection();
        self.now.wifi = self.radio(RadioKind::WiFi);
        self.now.bluetooth = self.radio(RadioKind::Bluetooth);
        if self.wlan.is_some() {
            self.read_networks();
        }
        if !self.watched && self.joining.is_none() {
            self.wlan = None;
        }
        // Taken out first: asking again may come back right away and needs the same lock.
        let answer = lock(&self.heard.gadgets).take();
        if let Some((_, found)) = answer.filter(|a| a.0 == self.asked) {
            self.awaited = None;
            if let Some(found) = found {
                self.now.gadgets = found;
            }
            if self.again {
                self.gadgets();
            }
        }
        if self.posted.as_ref() != Some(&self.now) {
            self.posted = Some(self.now.clone());
            (self.post)(self.now.clone());
        }
    }
}
impl Drop for Hub {
    fn drop(&mut self) {
        // Before `heard` goes, which its callback points to.
        self.wlan = None;
        if let Some(t) = self.status.take() {
            let _ = NetworkInformation::RemoveNetworkStatusChanged(t);
        }
        self.forget_radios();
    }
}
// The handle of the WLAN service may be used from any thread, and everything is only reached through the lock around the whole.
unsafe impl Send for Hub {}

fn run(commands: Receiver<Cmd>, post: Post<Net>) {
    let hub: Arc<Mutex<Option<Hub>>> = Arc::default();
    let weak = Arc::downgrade(&hub);
    let nudge = Nudge::new(move || {
        let Some(hub) = weak.upgrade() else { return };
        if let Some(h) = lock(&hub).as_mut() {
            h.refresh();
        };
    });
    {
        let mut slot = lock(&hub);
        let mut h = Hub::new(post, nudge);
        h.find_radios();
        h.gadgets();
        h.refresh();
        *slot = Some(h);
    }
    let mut due: Option<Instant> = None;
    loop {
        let got = match due {
            None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some(t) => commands.recv_timeout(t.saturating_duration_since(Instant::now())),
        };
        if got == Err(RecvTimeoutError::Disconnected) {
            break;
        }
        let mut slot = lock(&hub);
        let Some(h) = slot.as_mut() else { return };
        if let Ok(first) = got {
            for c in std::iter::once(first).chain(commands.try_iter().take(64)) {
                h.apply(c);
            }
        }
        if due.is_some_and(|t| Instant::now() >= t) {
            h.tick();
            due = None;
        }
        h.refresh();
        due = (h.watched || h.joining.is_some()).then(|| due.unwrap_or_else(|| Instant::now() + TICK));
    }
    let last = lock(&hub).take();
    drop(last);
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    /// Once for the whole run: test threads come and go, and Windows lets go of COM with the last of them.
    fn com() {
        static KEPT: std::sync::Once = std::sync::Once::new();
        KEPT.call_once(|| {
            unsafe { windows::Win32::System::Com::CoIncrementMTAUsage() }.expect("COM");
        });
    }

    fn seen(name: &str, signal: u32, secure: bool, connected: bool, profile: &str) -> Seen {
        Seen { ssid: name.as_bytes().to_vec(), signal, secure, connected, profile: profile.into(), ..Default::default() }
    }
    #[test]
    fn every_network_once_the_joined_one_first() {
        let n = networks(&[
            seen("far", 20, true, false, ""),
            seen("home", 40, true, false, "home"),
            seen("cafe", 90, false, false, ""),
            seen("home", 60, true, true, ""),
            seen("", 99, false, false, ""),
            seen("far", 30, true, false, ""),
        ]);
        assert_eq!(n.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["home", "cafe", "far"]);
        assert_eq!((n[0].signal, n[0].known, n[0].connected, n[0].secure), (0.6, true, true, true));
        assert_eq!((n[1].secure, n[1].known), (false, false));
        assert_eq!(n[2].signal, 0.3);
    }
    #[test]
    fn only_known_and_open_networks_can_be_joined() {
        let all = [seen("locked", 90, true, false, ""), seen("home", 90, true, false, ""), seen("home", 10, true, false, "Home 2"), seen("cafe", 50, false, false, "")];
        assert_eq!(way_in(&all, "home").map(|s| s.profile.as_str()), Some("Home 2"));
        assert_eq!(way_in(&all, "cafe").map(|s| s.signal), Some(50));
        assert!(way_in(&all, "locked").is_none());
        assert!(way_in(&all, "gone").is_none());
    }
    #[test]
    fn the_two_halves_of_a_gadget_are_one() {
        let part = |thing, name: &str, connected| Part { thing, name: name.into(), connected };
        let g = gadgets(
            vec![part(Some(1), "Zoom mouse", false), part(Some(2), "Buds", false), part(Some(2), "Buds LE", true), part(None, "Pen", false), part(Some(3), "", true)],
            &[(2, 80), (1, 50)],
        );
        assert_eq!(g.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(), ["Buds", "Pen", "Zoom mouse"]);
        assert_eq!((g[0].connected, g[0].battery), (true, Some(80)));
        assert_eq!(g[2].battery, None);
    }
    fn heard() -> Arc<Heard> {
        Arc::new(Heard { nudge: Nudge::new(|| {}), switched: AtomicBool::new(false), outcomes: Mutex::default(), gadgets: Mutex::default() })
    }
    #[test]
    fn a_network_without_a_name_is_left_out_and_a_signal_is_never_more_than_full() {
        let n = networks(&[seen("\0\0\0", 90, false, false, ""), seen("loud", u32::MAX, false, false, ""), seen("b", 5, false, false, ""), seen("a", 5, false, false, "")]);
        assert_eq!(n.iter().map(|n| (n.name.as_str(), n.signal)).collect::<Vec<_>>(), [("loud", 1.0), ("a", 0.05), ("b", 0.05)]);
        // Whatever bytes a stranger calls their network.
        let odd = Seen { ssid: vec![0xFF, b'x'], ..Default::default() };
        assert_eq!(networks(std::slice::from_ref(&odd))[0].name, "\u{FFFD}x");
        assert_eq!(way_in(std::slice::from_ref(&odd), "\u{FFFD}x").map(|s| s.ssid.clone()), Some(vec![0xFF, b'x']));
    }
    /// What the service hands to the callback, made by hand: the length of a name is not believed beyond the room for it.
    #[test]
    fn only_the_end_of_a_join_is_noted() {
        let heard = heard();
        let tell = |source: WLAN_NOTIFICATION_SOURCES, code: i32, data: Option<&mut WLAN_CONNECTION_NOTIFICATION_DATA>, size: usize| {
            let mut n = L2_NOTIFICATION_DATA { NotificationSource: source, NotificationCode: code as u32, dwDataSize: size as u32, ..Default::default() };
            n.pData = data.map_or(std::ptr::null_mut(), |d| d as *mut _ as *mut c_void);
            unsafe { notified(&mut n, Arc::as_ptr(&heard) as *mut c_void) };
            std::mem::take(&mut *lock(&heard.outcomes))
        };
        let mut c = WLAN_CONNECTION_NOTIFICATION_DATA { wlanReasonCode: 7, ..Default::default() };
        c.dot11Ssid = DOT11_SSID { uSSIDLength: 4, ..Default::default() };
        c.dot11Ssid.ucSSID[..4].copy_from_slice(b"home");
        let (acm, done, all) = (WLAN_NOTIFICATION_SOURCE_ACM, wlan_notification_acm_connection_complete.0, size_of::<WLAN_CONNECTION_NOTIFICATION_DATA>());
        assert_eq!(tell(acm, done, Some(&mut c), all), [("home".to_string(), 7)]);
        assert_eq!(tell(acm, done, Some(&mut c), 8), [], "too short to hold it");
        assert_eq!(tell(acm, done, None, all), []);
        assert_eq!(tell(acm, done + 1, Some(&mut c), all), []);
        assert_eq!(tell(WLAN_NOTIFICATION_SOURCES(acm.0 + 1), done, Some(&mut c), all), []);
        c.dot11Ssid.uSSIDLength = u32::MAX;
        assert_eq!(ssid(&c.dot11Ssid).len(), 32);
        assert_eq!(tell(acm, done, Some(&mut c), all)[0].0.len(), 32);
        // Nothing at all.
        unsafe { notified(std::ptr::null_mut(), std::ptr::null_mut()) };
    }
    #[test]
    fn the_answer_for_gadgets_is_delivered_however_the_questions_end() {
        let heard = heard();
        let bag =
            |number, answered| Bag { heard: heard.clone(), number, parts: vec![Part { thing: Some(1), name: "Buds".into(), connected: true }], charge: vec![(1, 250)], answered };
        drop(bag(1, false));
        assert_eq!(lock(&heard.gadgets).take(), Some((1, None)));
        drop(bag(2, true));
        assert_eq!(lock(&heard.gadgets).take(), Some((2, Some(vec![Gadget { name: "Buds".into(), connected: true, battery: Some(100) }]))));
    }
    #[test]
    fn a_property_is_taken_only_as_what_it_is() {
        use windows::Foundation::PropertyValue;
        com();
        let map: windows_collections::IMap<HSTRING, IInspectable> = windows::Foundation::Collections::PropertySet::new().and_then(|s| s.cast()).expect("a map");
        for (name, v) in [(CHARGE, PropertyValue::CreateUInt8(55)), (CONNECTED, PropertyValue::CreateBoolean(true))] {
            map.Insert(&HSTRING::from(name), &v.expect("value")).expect("kept");
        }
        let view = map.GetView().expect("view");
        assert_eq!(property::<u8>(&view, CHARGE), Some(55));
        assert_eq!(property::<bool>(&view, CONNECTED), Some(true));
        assert_eq!(property::<GUID>(&view, CHARGE), None);
        assert_eq!(property::<u8>(&view, THING), None);
    }
    /// A hub that only listens, with what it posts.
    fn hub() -> (Hub, Arc<Mutex<Vec<Net>>>) {
        com();
        let posts = Arc::new(Mutex::new(vec![]));
        let to = posts.clone();
        (Hub::new(Arc::new(move |n| lock(&to).push(n)), Nudge::new(|| {})), posts)
    }
    #[test]
    fn a_join_ends_with_what_windows_says_of_it() {
        let (mut h, posts) = hub();
        let say = |h: &mut Hub, name: &str, reason| {
            lock(&h.heard.outcomes).push((name.to_string(), reason));
            h.refresh();
            (h.joining.as_ref().map(|j| j.0.clone()), h.now.failed.clone())
        };
        h.joining = Some(("home".into(), Instant::now()));
        let waiting = (Some("home".to_string()), None);
        assert_eq!(say(&mut h, "other", 5), waiting);
        assert_eq!(say(&mut h, "home", 5), (None, Some("home".into())));
        assert_eq!(say(&mut h, "other", 0), (None, Some("home".into())));
        assert_eq!(say(&mut h, "home", 9), (None, Some("home".into())));
        // Joined after all, later and by itself.
        assert_eq!(say(&mut h, "home", 0), (None, None));
        h.joining = Some(("home".into(), Instant::now()));
        assert_eq!(say(&mut h, "home", 0), (None, None));
        // Never a word: after a while it has failed. A computer that has only just started cannot look that far back.
        if let Some(long_ago) = Instant::now().checked_sub(PATIENCE + Duration::from_secs(1)) {
            h.joining = Some(("far".into(), long_ago));
            h.refresh();
            assert_eq!((h.joining.is_none(), h.now.failed.clone()), (true, Some("far".into())));
        }
        // The same again is not told again.
        let told = lock(&posts).len();
        h.refresh();
        h.refresh();
        assert!(lock(&posts).len() <= told + 1);
        assert_eq!(lock(&posts).last(), Some(&h.now));
    }
    #[test]
    fn only_the_answer_to_the_last_question_for_gadgets_counts() {
        let (mut h, _) = hub();
        let buds = vec![Gadget { name: "Buds".into(), ..Default::default() }];
        let answer = |h: &mut Hub, number, found| {
            *lock(&h.heard.gadgets) = Some((number, found));
            h.refresh();
        };
        (h.asked, h.awaited) = (3, Some(Instant::now()));
        answer(&mut h, 2, Some(buds.clone()));
        assert!(h.now.gadgets.is_empty() && h.awaited.is_some());
        answer(&mut h, 3, Some(buds.clone()));
        assert!(h.now.gadgets == buds && h.awaited.is_none());
        // A question that broke off keeps what is known.
        answer(&mut h, 3, None);
        assert_eq!(h.now.gadgets, buds);
        // Without Bluetooth there is nothing, and nothing late brings it back.
        h.gadgets();
        assert!(h.now.gadgets.is_empty());
        answer(&mut h, 3, Some(buds));
        assert!(h.now.gadgets.is_empty());
    }
    /// The name is nobody's, so nothing is joined.
    #[test]
    fn a_network_that_is_not_there_cannot_be_joined() {
        let (mut h, _) = hub();
        let name = format!("Suave.Test.none.{}", std::process::id());
        h.joining = Some(("home".into(), Instant::now()));
        h.apply(Cmd::Join(name.clone()));
        assert!(h.joining.is_none());
        assert_eq!(h.now.failed.as_ref(), Some(&name));
        // The line to the service is let go of again.
        h.refresh();
        assert!(h.wlan.is_none());
        assert_eq!(h.now.failed, Some(name));
    }
    /// Reads only.
    #[test]
    fn the_state_is_told_at_the_start_and_a_dropped_sender_ends_it() {
        let (told, heard) = channel();
        let kept = Arc::new(());
        let held = kept.clone();
        let tx = start(Arc::new(move |n: Net| {
            let _ = &held;
            let _ = told.send(n);
        }));
        let first = heard.recv_timeout(Duration::from_secs(20)).expect("told");
        assert!(first.bars <= 4);
        tx.send(Cmd::Look).expect("running");
        drop(tx);
        let begun = Instant::now();
        while Arc::strong_count(&kept) > 1 && begun.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(Arc::strong_count(&kept), 1);
    }
    /// Reads the connection, the radios and the devices; joins, leaves and switches nothing.
    #[test]
    fn the_network_of_this_computer_can_be_read() {
        com();
        let posts = Arc::new(Mutex::new(vec![]));
        let to = posts.clone();
        let mut h = Hub::new(Arc::new(move |n| lock(&to).push(n)), Nudge::new(|| {}));
        h.find_radios();
        h.gadgets();
        h.apply(Cmd::Watch(true));
        h.refresh();
        assert!(h.now.bars <= 4);
        assert!(h.now.networks.windows(2).all(|p| p[0].connected >= p[1].connected));
        h.apply(Cmd::Watch(false));
        h.refresh();
        assert!(h.wlan.is_none());
        assert!(!lock(&posts).is_empty());
    }
    #[test]
    fn the_questions_for_gadgets_are_understood_by_windows() {
        com();
        let heard = Arc::new(Heard { nudge: Nudge::new(|| {}), switched: AtomicBool::new(false), outcomes: Mutex::default(), gadgets: Mutex::default() });
        ask_gadgets(Bag { heard: heard.clone(), number: 7, parts: vec![], charge: vec![], answered: false });
        for _ in 0..200 {
            std::thread::sleep(Duration::from_millis(50));
            if lock(&heard.gadgets).is_some() {
                break;
            }
        }
        assert!(lock(&heard.gadgets).as_ref().is_some_and(|g| g.0 == 7 && g.1.is_some()), "a question was refused");
    }
}
