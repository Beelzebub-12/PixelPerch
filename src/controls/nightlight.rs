//! Night light. Windows keeps its on/off state in a CloudStore registry
//! blob and applies a change when a newer blob is written. The format is
//! undocumented, so anything that doesn't match it is left alone.

const KEY: windows::core::PCWSTR = windows::core::w!(
    r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate"
);

/// The value Windows writes before night light was ever turned on.
const NEVER_USED_LEN: usize = 13;
const STATE_AT: usize = 18;
const ON: u8 = 0x15;
const OFF: u8 = 0x13;

/// Unsigned LEB128, as the blob stores its timestamps.
pub fn leb128(mut v: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return out;
        }
        out.push(b | 0x80);
    }
}

const HEAD: [u8; 10] = [0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06];
const MID: [u8; 3] = [0x2A, 0x2B, 0x0E];

/// Whether the blob says night light is on; None for a format we don't know.
pub fn is_on(data: &[u8]) -> Option<bool> {
    if data.len() == NEVER_USED_LEN && data[..9] == HEAD[..9] {
        return Some(false);
    }
    if data.len() <= STATE_AT || data[..10] != HEAD || data[15..18] != MID {
        return None;
    }
    match data[STATE_AT] {
        ON => Some(true),
        OFF => Some(false),
        _ => None,
    }
}

/// A state blob saying `on`, stamped `unix_secs` (and `filetime` inside).
pub fn blob(on: bool, unix_secs: u64, filetime: u64) -> Vec<u8> {
    let mut b = HEAD.to_vec();
    b.extend(leb128(unix_secs));
    b.extend(MID);
    b.push(if on { ON } else { OFF });
    b.extend([0x43, 0x42, 0x01, 0x00]);
    if on {
        b.extend([0x10, 0x00]);
    }
    b.extend([0xD0, 0x0A, 0x02, 0xC6, 0x14]);
    b.extend(leb128(filetime));
    b.extend([0x00, 0x00, 0x00, 0x00]);
    b
}

/// The current state; None when the value is missing or unfamiliar.
pub fn read() -> Option<bool> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
    let mut buf = vec![0u8; 256];
    let mut len = buf.len() as u32;
    let r = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, KEY, windows::core::w!("Data"), RRF_RT_REG_BINARY, None, Some(buf.as_mut_ptr().cast()), Some(&mut len))
    };
    if r.is_err() {
        return None;
    }
    buf.truncate(len as usize);
    is_on(&buf)
}

/// Turns night light on or off. Refuses when the stored value isn't one
/// this code understands, so an unknown format is never overwritten.
pub fn set(on: bool) -> Result<(), String> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_BINARY, RegSetKeyValueW};
    if read().is_none() {
        return Err("Night light can't be changed on this Windows build".into());
    }
    let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(|e| e.to_string())?;
    // FILETIME: 100 ns ticks since 1601.
    let filetime = unix.as_nanos() as u64 / 100 + 116_444_736_000_000_000;
    let data = blob(on, unix.as_secs(), filetime);
    let r = unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, KEY, windows::core::w!("Data"), REG_BINARY.0, Some(data.as_ptr().cast()), data.len() as u32)
    };
    r.ok().map_err(|e| e.message().to_string())?;
    // Windows' own CloudStore sends this "store changed" ping when it saves;
    // without it Windows notices a direct write only later.
    super::system::publish_wnf(CLOUDSTORE_CHANGED, &[])
}

/// The empty notification Windows.CloudStore.dll publishes after a save.
const CLOUDSTORE_CHANGED: u64 = 0x1282_0D3A_A3BC_0875;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_are_unsigned_leb128() {
        assert_eq!(leb128(1_752_830_477), [0x8D, 0xA4, 0xE8, 0xC3, 0x06]);
        assert_eq!(leb128(5), [0x05]);
        assert_eq!(leb128(300), [0xAC, 0x02]);
    }

    #[test]
    fn the_never_used_value_reads_as_off() {
        let never = [0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x2A, 0x00, 0x00, 0x00];
        assert_eq!(is_on(&never), Some(false));
        assert_eq!(is_on(&[1, 2, 3]), None);
    }

    #[test]
    fn on_differs_from_off_by_the_state_byte_and_two_inserted_bytes() {
        let (ts, ft) = (1_752_830_477, 133_960_000_000_000_000);
        let on = blob(true, ts, ft);
        let off = blob(false, ts, ft);
        assert_eq!(is_on(&on), Some(true));
        assert_eq!(is_on(&off), Some(false));
        assert_eq!(&off[..10], [0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06]);
        assert_eq!(&off[10..15], leb128(ts).as_slice());
        assert_eq!(&off[15..23], [0x2A, 0x2B, 0x0E, OFF, 0x43, 0x42, 0x01, 0x00]);
        assert_eq!((on[STATE_AT], &on[23..25]), (ON, &[0x10, 0x00][..]));
        let mut stripped = on.clone();
        stripped.drain(23..25);
        stripped[STATE_AT] = OFF;
        assert_eq!(stripped, off);
        assert!(off.ends_with(&[0x00, 0x00, 0x00, 0x00]));
    }
}
