//! Network, volume and battery state for the bar's system button. On
//! Windows 11 these are not tray icons, so we read them ourselves. Every
//! read is self-contained: COM objects are released and buffers freed
//! before returning, and any failure gives "unknown", never an error.

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
use windows::Win32::NetworkManagement::IpHelper::{
    GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::NetworkListManager::{
    INetworkListManager, NLM_CONNECTIVITY_IPV4_INTERNET, NLM_CONNECTIVITY_IPV6_INTERNET, NetworkListManager,
};
use windows::Win32::Networking::WinSock::AF_UNSPEC;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Network {
    #[default]
    Offline,
    Wifi,
    Ethernet,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Status {
    pub network: Network,
    /// Master volume 0..=1 and whether it is muted; `None` without a device.
    pub volume: Option<(f32, bool)>,
    /// Charge 0..=100 and whether it is charging; `None` on desktops.
    pub battery: Option<(u8, bool)>,
}

const IF_TYPE_ETHERNET: u32 = 6;
const IF_TYPE_WIFI: u32 = 71;

/// Windows' own verdict: the same source as its network icon. `None` when
/// the service cannot be asked.
fn internet() -> Option<bool> {
    // SAFETY: COM is initialised on this thread; the interface is released
    // when it goes out of scope.
    unsafe {
        let nlm: INetworkListManager = CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL).ok()?;
        let c = nlm.GetConnectivity().ok()?;
        Some(c.0 & (NLM_CONNECTIVITY_IPV4_INTERNET.0 | NLM_CONNECTIVITY_IPV6_INTERNET.0) != 0)
    }
}

fn network() -> Network {
    let kind = adapter_kind();
    match internet() {
        // Online: show what carries it (Wi-Fi or cable), cable if unsure.
        Some(true) => match kind {
            Network::Offline => Network::Ethernet,
            k => k,
        },
        Some(false) => Network::Offline,
        // The service did not answer: fall back to the adapters alone.
        None => kind,
    }
}

/// The kind of the first adapter that is up and has a default gateway.
fn adapter_kind() -> Network {
    // Gateways are only listed when asked for; without them every adapter
    // looks unrouted.
    let flags = GAA_FLAG_INCLUDE_GATEWAYS
        | GAA_FLAG_SKIP_ANYCAST
        | GAA_FLAG_SKIP_MULTICAST
        | GAA_FLAG_SKIP_DNS_SERVER;
    // Grow the buffer as the API asks, a few times at most.
    let mut size = 16 * 1024u32;
    for _ in 0..4 {
        // u64 elements keep the buffer aligned for the structures in it.
        let mut buf = vec![0u64; (size as usize).div_ceil(8)];
        let first = buf.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
        // SAFETY: `buf` holds at least `size` writable bytes.
        let status = unsafe { GetAdaptersAddresses(AF_UNSPEC.0 as u32, flags, None, Some(first), &mut size) };
        if status == 111 {
            // ERROR_BUFFER_OVERFLOW: `size` now holds what is needed.
            continue;
        }
        if status != 0 {
            return Network::Offline;
        }
        let mut best = Network::Offline;
        let mut node = first.cast_const();
        // Bounded walk over the list the API wrote into `buf`.
        for _ in 0..256 {
            if node.is_null() {
                break;
            }
            // SAFETY: every node lives inside `buf`, which outlives the loop.
            let a = unsafe { &*node };
            let up = a.OperStatus == IfOperStatusUp;
            let routed = !a.FirstGatewayAddress.is_null();
            if up && routed {
                match a.IfType {
                    IF_TYPE_ETHERNET => return Network::Ethernet,
                    IF_TYPE_WIFI => best = Network::Wifi,
                    _ => {}
                }
            }
            node = a.Next.cast_const();
        }
        return best;
    }
    Network::Offline
}

fn volume() -> Option<(f32, bool)> {
    // SAFETY: COM is initialised on this (UI) thread; every interface is
    // released when it goes out of scope.
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = devices.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
        let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
        let level = endpoint.GetMasterVolumeLevelScalar().ok()?;
        let muted = endpoint.GetMute().ok()?.as_bool();
        Some((level.clamp(0.0, 1.0), muted))
    }
}

fn battery() -> Option<(u8, bool)> {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: `s` is a valid out-pointer.
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    // 128: no system battery; 255: unknown.
    if s.BatteryFlag & 128 != 0 || s.BatteryFlag == 255 || s.BatteryLifePercent > 100 {
        return None;
    }
    Some((s.BatteryLifePercent, s.ACLineStatus == 1))
}

pub fn read() -> Status {
    Status {
        network: network(),
        volume: volume(),
        battery: battery(),
    }
}

/// Icon-font glyphs (Segoe Fluent Icons / MDL2 Assets) for a status.
pub fn glyphs(s: &Status) -> Vec<&'static str> {
    let mut out = vec![match s.network {
        Network::Ethernet => "\u{E839}",
        Network::Wifi => "\u{E701}",
        Network::Offline => "\u{F384}",
    }];
    out.push(match s.volume {
        Some((_, true)) | None => "\u{E74F}",
        Some((v, false)) if v < 0.34 => "\u{E993}",
        Some((v, false)) if v < 0.67 => "\u{E994}",
        Some(_) => "\u{E995}",
    });
    if let Some((pct, charging)) = s.battery {
        // Battery0..Battery10 are E850..E859 then E83F; charging ones EAB6..
        let step = (u32::from(pct) + 5) / 10;
        let base = if charging { 0xEAB6 } else { 0xE850 };
        let code = if !charging && step >= 10 {
            0xE83F
        } else {
            base + step.min(9)
        };
        out.push(battery_glyph(code));
    }
    out
}

fn battery_glyph(code: u32) -> &'static str {
    // A small table instead of leaking strings: one entry per code point.
    const TABLE: [(u32, &str); 21] = [
        (0xE850, "\u{E850}"),
        (0xE851, "\u{E851}"),
        (0xE852, "\u{E852}"),
        (0xE853, "\u{E853}"),
        (0xE854, "\u{E854}"),
        (0xE855, "\u{E855}"),
        (0xE856, "\u{E856}"),
        (0xE857, "\u{E857}"),
        (0xE858, "\u{E858}"),
        (0xE859, "\u{E859}"),
        (0xE83F, "\u{E83F}"),
        (0xEAB6, "\u{EAB6}"),
        (0xEAB7, "\u{EAB7}"),
        (0xEAB8, "\u{EAB8}"),
        (0xEAB9, "\u{EAB9}"),
        (0xEABA, "\u{EABA}"),
        (0xEABB, "\u{EABB}"),
        (0xEABC, "\u{EABC}"),
        (0xEABD, "\u{EABD}"),
        (0xEABE, "\u{EABE}"),
        (0xEABF, "\u{EABF}"),
    ];
    TABLE
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("\u{E83F}", |(_, g)| g)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_never_fails() {
        let s = read();
        assert!(!glyphs(&s).is_empty());
    }

    #[test]
    fn glyphs_follow_the_state() {
        let mut s = Status {
            network: Network::Wifi,
            volume: Some((0.9, false)),
            battery: None,
        };
        assert_eq!(glyphs(&s), vec!["\u{E701}", "\u{E995}"]);
        s.volume = Some((0.9, true));
        s.battery = Some((100, false));
        assert_eq!(glyphs(&s), vec!["\u{E701}", "\u{E74F}", "\u{E83F}"]);
        s.battery = Some((42, true));
        assert_eq!(glyphs(&s)[2], "\u{EABA}");
    }
}
