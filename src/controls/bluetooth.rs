//! The Bluetooth device list shown inside the island: paired devices, which
//! are connected, and connect/disconnect for headphones and speakers.
//!
//! Windows has no public "connect this paired device" call. For audio
//! devices the Bluetooth audio driver takes a one-shot reconnect or
//! disconnect request on its kernel-streaming filter, which is what this
//! uses; other devices (mice, keyboards) connect by themselves when used.

use windows::Devices::Enumeration::{DeviceInformation, DeviceInformationKind};
use windows::Foundation::IReference;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW, CR_SUCCESS,
};
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{GUID, HSTRING, Interface, PCWSTR};

#[derive(Clone, Debug, PartialEq)]
pub struct BtDevice {
    /// "00:11:22:aa:bb:cc".
    pub address: String,
    pub name: String,
    pub connected: bool,
    /// Headphones or a speaker: these can be connected from the list.
    pub audio: bool,
}

/// Whether a kernel-streaming filter path belongs to the Bluetooth device
/// with `address` (paths carry the address as 12 hex digits).
pub fn address_in_path(address: &str, path: &str) -> bool {
    let hex: String = address.chars().filter(|c| c.is_ascii_hexdigit()).collect::<String>().to_ascii_lowercase();
    let path = path.to_ascii_lowercase();
    hex.len() == 12 && (path.contains("bthenum") || path.contains("bthhfenum")) && path.contains(&hex)
}

const CLASSIC_PROTOCOL: &str = "{e0cbf06c-cd8b-4647-bb8a-263b43f0f974}";
const IS_CONNECTED: &str = "System.Devices.Aep.IsConnected";
const ADDRESS: &str = "System.Devices.Aep.DeviceAddress";
const KSCATEGORY_AUDIO: GUID = GUID::from_u128(0x6994ad04_93ef_11d0_a3cc_00a0c9223196);
const KSPROPSETID_BT_AUDIO: GUID = GUID::from_u128(0x7fa06c40_b8f6_4c7e_8556_e8c33a12e54d);
const ONESHOT_RECONNECT: u32 = 0;
const ONESHOT_DISCONNECT: u32 = 1;
const KSPROPERTY_TYPE_GET: u32 = 1;
const IOCTL_KS_PROPERTY: u32 = 0x002F_0003;

#[repr(C)]
struct KsProperty {
    set: GUID,
    id: u32,
    flags: u32,
}

fn lookup_bool(d: &DeviceInformation, key: &str) -> Option<bool> {
    let v = d.Properties().ok()?.Lookup(&HSTRING::from(key)).ok()?;
    v.cast::<IReference<bool>>().ok()?.Value().ok()
}

fn lookup_string(d: &DeviceInformation, key: &str) -> Option<String> {
    let v = d.Properties().ok()?.Lookup(&HSTRING::from(key)).ok()?;
    let pv: windows::Foundation::IPropertyValue = v.cast().ok()?;
    pv.GetString().ok().map(|s| s.to_string_lossy())
}

/// Kernel-streaming audio filter paths (headphones and speakers among them).
fn audio_filters() -> Vec<String> {
    unsafe {
        let mut len = 0u32;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &KSCATEGORY_AUDIO, PCWSTR::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&KSCATEGORY_AUDIO, PCWSTR::null(), &mut buf, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
            return Vec::new();
        }
        buf.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// Association endpoints (paired or nearby devices) matching `aqs`, with
/// the extra `props` read.
pub fn aep_find(aqs: &str, props: &[&str]) -> Vec<DeviceInformation> {
    let props: Vec<HSTRING> = props.iter().map(|p| HSTRING::from(*p)).collect();
    let props = windows::Foundation::Collections::IIterable::<HSTRING>::from(props);
    DeviceInformation::FindAllAsyncWithKindAqsFilterAndAdditionalProperties(&HSTRING::from(aqs), &props, DeviceInformationKind::AssociationEndpoint)
        .and_then(|op| op.join())
        .map(|v| v.into_iter().collect())
        .unwrap_or_default()
}

/// Paired classic Bluetooth devices, connected first.
pub fn devices() -> Vec<BtDevice> {
    let aqs = format!("System.Devices.Aep.ProtocolId:=\"{CLASSIC_PROTOCOL}\" AND System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True");
    let found = aep_find(&aqs, &[IS_CONNECTED, ADDRESS]);
    let filters = audio_filters();
    let mut list: Vec<BtDevice> = found
        .into_iter()
        .filter_map(|d| {
            let address = lookup_string(&d, ADDRESS)?;
            let name = d.Name().ok()?.to_string_lossy();
            Some(BtDevice {
                audio: filters.iter().any(|f| address_in_path(&address, f)),
                connected: lookup_bool(&d, IS_CONNECTED).unwrap_or(false),
                address,
                name,
            })
        })
        .collect();
    list.sort_by(|a, b| b.connected.cmp(&a.connected).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    list
}

/// Connects or disconnects a paired headphone or speaker.
pub fn set_connected(address: &str, on: bool) -> Result<(), String> {
    let prop = KsProperty { set: KSPROPSETID_BT_AUDIO, id: if on { ONESHOT_RECONNECT } else { ONESHOT_DISCONNECT }, flags: KSPROPERTY_TYPE_GET };
    let mut any = false;
    for path in audio_filters().iter().filter(|p| address_in_path(address, p)) {
        unsafe {
            let Ok(h) = CreateFileW(&HSTRING::from(path.as_str()), (GENERIC_READ | GENERIC_WRITE).0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, None)
            else {
                continue;
            };
            let mut returned = 0u32;
            let ok = DeviceIoControl(h, IOCTL_KS_PROPERTY, Some((&prop as *const KsProperty).cast()), size_of::<KsProperty>() as u32, None, 0, Some(&mut returned), None);
            any |= ok.is_ok();
            let _ = CloseHandle(h);
        }
    }
    if any { Ok(()) } else { Err("That device can only be connected from Windows' Bluetooth settings".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_paths_match_the_device_address() {
        let path = r"\\?\BTHENUM#{0000110b-0000-1000-8000-00805f9b34fb}_LOCALMFG&0002#7&2a1b&0&A1B2C3D4E5F6_C00000000#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\whsbtsnk";
        assert!(address_in_path("a1:b2:c3:d4:e5:f6", path));
        assert!(!address_in_path("00:11:22:33:44:55", path));
        let usb = r"\\?\USB#VID_1234&PID_5678&MI_00#A1B2C3D4E5F6#{6994ad04-93ef-11d0-a3cc-00a0c9223196}\global";
        assert!(!address_in_path("a1:b2:c3:d4:e5:f6", usb));
    }

    /// Counts only: the devices' names are the user's.
    #[test]
    #[ignore = "reads this PC's paired devices"]
    fn live_paired_devices_are_listed() {
        let t = std::time::Instant::now();
        let list = devices();
        println!("paired: {}, connected: {}, audio: {}, took {} ms", list.len(), list.iter().filter(|d| d.connected).count(), list.iter().filter(|d| d.audio).count(), t.elapsed().as_millis());
        let any = |aqs: &str| aep_find(aqs, &[ADDRESS]).len();
        let paired = "System.Devices.Aep.IsPaired:=System.StructuredQueryType.Boolean#True";
        println!("classic, no address check: {}", any(&format!("System.Devices.Aep.ProtocolId:=\"{CLASSIC_PROTOCOL}\" AND {paired}")));
        println!("any protocol paired: {}", any(paired));
        let with_address = aep_find(paired, &[ADDRESS]).iter().filter(|d| lookup_string(d, ADDRESS).is_some()).count();
        println!("any protocol paired with an address: {with_address}");
    }

    /// As the app asks: on a thread of its own, from a UI thread, with the
    /// "just connected" watcher running. Counts only.
    #[test]
    #[ignore = "reads this PC's paired devices"]
    fn live_paired_devices_are_listed_as_the_app_asks() {
        let _queue = crate::ui_thread().unwrap();
        let (tx, _rx) = crate::events::EventSender::new(windows::Win32::Foundation::HWND::default());
        let _watch = crate::popups::sources::BluetoothWatch::new(tx).unwrap();
        for round in 0..3 {
            let (send, got) = std::sync::mpsc::channel();
            let t = std::time::Instant::now();
            crate::net::spawn("controls-list", move || {
                let _ = send.send(devices().len());
            });
            let n = got.recv_timeout(std::time::Duration::from_secs(20));
            println!("round {round}: {n:?} after {} ms", t.elapsed().as_millis());
        }
    }
}
