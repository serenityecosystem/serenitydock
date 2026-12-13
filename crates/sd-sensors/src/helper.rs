//! Wire format between the app and the hardware helper (phase 4b).
//!
//! The app owns both channels and the helper (elevated, LibreHardwareMonitor
//! inside) connects to them:
//!
//! * **Shared memory** `Local\SerenityDock.Hw.v1`, 4096 bytes, written by the
//!   helper and read by the app. A seqlock keeps reads consistent without a
//!   lock shared across processes.
//! * **Named pipe** `\\.\pipe\SerenityDock.HwHelper.<session>`, app to
//!   helper only: which indicators to read and how often. When the pipe
//!   closes, the helper exits.
//!
//! Every multi-byte field is little-endian. The C# side in `helper/` mirrors
//! this file; the golden byte vectors in the tests below are checked by both.
//!
//! ```text
//! offset size  field
//!      0    4  magic           0x57484453 ("SDHW")
//!      4    2  version         1
//!      6    2  count           entries in use, at most 64
//!      8    4  seq             seqlock counter, odd while the helper writes
//!     12    4  helper_pid
//!     16    8  heartbeat_ms    helper's GetTickCount64 at the last write
//!     24    4  flags           bit 0 elevated, bit 1 CPU temperature readable
//!     28    4  reserved
//!     32  512  entries[64]     { u16 sensor id, u8 quality, u8 reserved, f32 value }
//! ```

use sd_core::sensor::{SensorId, SensorSet};

use crate::model::{Quality, Values};

pub const SHM_NAME: &str = r"Local\SerenityDock.Hw.v1";
pub const SHM_SIZE: usize = 4096;
pub const PIPE_PREFIX: &str = r"\\.\pipe\SerenityDock.HwHelper.";
pub const TASK_NAME: &str = r"SerenityDock\HwHelper";
pub const HELPER_EXE: &str = "SerenityDock.HwHelper.exe";
pub const HELPER_DIR: &str = "hwhelper";

pub const MAGIC: u32 = 0x5748_4453;
pub const VERSION: u16 = 1;
pub const MAX_ENTRIES: usize = 64;
pub const HEADER_LEN: usize = 32;
pub const ENTRY_LEN: usize = 8;
pub const FRAME_LEN: usize = HEADER_LEN + MAX_ENTRIES * ENTRY_LEN;
pub const SEQ_OFFSET: usize = 8;

pub const FLAG_ELEVATED: u32 = 1;
pub const FLAG_CPU_TEMP: u32 = 2;

const _: () = assert!(FRAME_LEN == 544);
const _: () = assert!(FRAME_LEN <= SHM_SIZE);
const _: () = assert!(
    SEQ_OFFSET.is_multiple_of(4),
    "seq must be 4-byte aligned for atomic access"
);

/// Pipe name for a Windows session; pipes are machine-wide, so the session
/// keeps two signed-in users apart.
pub fn pipe_name(session: u32) -> String {
    format!("{PIPE_PREFIX}{session}")
}

/// What the helper last published.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Frame {
    pub seq: u32,
    pub helper_pid: u32,
    pub heartbeat_ms: u64,
    pub flags: u32,
    pub values: Values,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// All zero: the helper has not written yet.
    Empty,
    BadMagic(u32),
    UnsupportedVersion(u16),
    /// Odd sequence number: caught the helper mid-write.
    Torn,
}

fn u16_at(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}

fn u32_at(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn u64_at(b: &[u8], o: usize) -> u64 {
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[o..o + 8]);
    u64::from_le_bytes(a)
}

/// Parse a copied frame. Unknown sensor ids and non-finite values are
/// skipped, so a newer helper cannot confuse an older app.
pub fn decode(b: &[u8; FRAME_LEN]) -> Result<Frame, DecodeError> {
    let magic = u32_at(b, 0);
    if magic == 0 && b.iter().all(|x| *x == 0) {
        return Err(DecodeError::Empty);
    }
    if magic != MAGIC {
        return Err(DecodeError::BadMagic(magic));
    }
    let version = u16_at(b, 4);
    if version != VERSION {
        return Err(DecodeError::UnsupportedVersion(version));
    }
    let seq = u32_at(b, SEQ_OFFSET);
    if !seq.is_multiple_of(2) {
        return Err(DecodeError::Torn);
    }
    let count = (u16_at(b, 6) as usize).min(MAX_ENTRIES);
    let mut values = Values::default();
    for i in 0..count {
        let o = HEADER_LEN + i * ENTRY_LEN;
        let Some(id) = SensorId::ALL.get(u16_at(b, o) as usize).copied() else {
            continue;
        };
        let quality = if b[o + 2] == 1 {
            Quality::Estimated
        } else {
            Quality::Measured
        };
        let value = f32::from_le_bytes([b[o + 4], b[o + 5], b[o + 6], b[o + 7]]);
        values.set(id, value, quality);
    }
    Ok(Frame {
        seq,
        helper_pid: u32_at(b, 12),
        heartbeat_ms: u64_at(b, 16),
        flags: u32_at(b, 24),
        values,
    })
}

/// Build a frame (the helper's job; here for tests and the golden vector).
pub fn encode(frame: &Frame) -> [u8; FRAME_LEN] {
    let mut b = [0u8; FRAME_LEN];
    b[0..4].copy_from_slice(&MAGIC.to_le_bytes());
    b[4..6].copy_from_slice(&VERSION.to_le_bytes());
    b[8..12].copy_from_slice(&frame.seq.to_le_bytes());
    b[12..16].copy_from_slice(&frame.helper_pid.to_le_bytes());
    b[16..24].copy_from_slice(&frame.heartbeat_ms.to_le_bytes());
    b[24..28].copy_from_slice(&frame.flags.to_le_bytes());
    let mut count = 0usize;
    for id in SensorId::ALL {
        let Some((value, quality)) = frame.values.get(id) else {
            continue;
        };
        let o = HEADER_LEN + count * ENTRY_LEN;
        b[o..o + 2].copy_from_slice(&(id.index() as u16).to_le_bytes());
        b[o + 2] = u8::from(quality == Quality::Estimated);
        b[o + 4..o + 8].copy_from_slice(&value.to_le_bytes());
        count += 1;
    }
    b[6..8].copy_from_slice(&(count as u16).to_le_bytes());
    b
}

/// The reader's view of the shared region. On Windows it is backed by the
/// mapped view; tests use an in-memory fake that can simulate torn writes.
pub trait Region {
    /// Atomic load of the sequence counter with acquire ordering.
    fn load_seq(&self) -> u32;
    /// Copy the whole frame. May race with the writer; the seqlock check
    /// around it decides whether the copy is usable.
    fn copy(&self, out: &mut [u8; FRAME_LEN]);
}

/// Attempts before giving up on one sample.
pub const READ_ATTEMPTS: u32 = 3;

/// Seqlock read: sequence, copy, sequence again; equal and even means the
/// copy is a consistent frame.
pub fn read(region: &impl Region) -> Result<Frame, DecodeError> {
    let mut buf = [0u8; FRAME_LEN];
    for _ in 0..READ_ATTEMPTS {
        let before = region.load_seq();
        if !before.is_multiple_of(2) {
            std::hint::spin_loop();
            continue;
        }
        region.copy(&mut buf);
        let after = region.load_seq();
        if before == after {
            return decode(&buf);
        }
    }
    Err(DecodeError::Torn)
}

/// A frame older than this is stale: the helper hung or died.
pub fn stale_after_ms(interval_ms: u32) -> u64 {
    u64::from(interval_ms) * 3 + 1000
}

pub fn is_fresh(frame: &Frame, now_ms: u64, interval_ms: u32) -> bool {
    now_ms.saturating_sub(frame.heartbeat_ms) <= stale_after_ms(interval_ms)
}

/// Indicators the helper can supply.
pub const COVERS: SensorSet = SensorSet::EMPTY
    .with(SensorId::CpuTemp)
    .with(SensorId::CpuFan)
    .with(SensorId::GpuTemp)
    .with(SensorId::GpuLoad)
    .with(SensorId::GpuClock)
    .with(SensorId::GpuFan)
    .with(SensorId::PowerTotal);

// ---- control messages (app to helper) -------------------------------------

pub const CONTROL_LEN: usize = 16;
pub const CONTROL_MAGIC: u16 = 0x4453;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    /// Read `wanted` every `interval_ms`. An empty set means idle.
    Config { interval_ms: u32, wanted: SensorSet },
    /// The app is closing; exit now.
    Bye,
}

impl Control {
    pub fn encode(self) -> [u8; CONTROL_LEN] {
        let mut b = [0u8; CONTROL_LEN];
        b[0..2].copy_from_slice(&CONTROL_MAGIC.to_le_bytes());
        b[3] = VERSION as u8;
        match self {
            Control::Config { interval_ms, wanted } => {
                b[2] = 1;
                b[4..8].copy_from_slice(&interval_ms.to_le_bytes());
                b[8..12].copy_from_slice(&u32::from(wanted.bits()).to_le_bytes());
            }
            Control::Bye => b[2] = 2,
        }
        b
    }

    pub fn decode(b: &[u8; CONTROL_LEN]) -> Option<Control> {
        if u16_at(b, 0) != CONTROL_MAGIC || u16::from(b[3]) != VERSION {
            return None;
        }
        match b[2] {
            1 => Some(Control::Config {
                interval_ms: u32_at(b, 4),
                wanted: SensorSet::from_bits((u32_at(b, 8) & 0xFFFF) as u16),
            }),
            2 => Some(Control::Bye),
            _ => None,
        }
    }
}

// ---- scheduled task -------------------------------------------------------

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// Task Scheduler definition for the helper: runs as the signed-in user with
/// highest privileges, only on demand (the app starts it), never stopped for
/// running long or for switching to battery.
pub fn task_xml(user: &str, helper_exe: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <RegistrationInfo>
    <Author>serenityecosystem</Author>
    <Description>Serenity Dock hardware helper. Reads CPU temperature, fans and power with LibreHardwareMonitor for Serenity Dock. Started by Serenity Dock; exits when it closes.</Description>
  </RegistrationInfo>
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowHardTerminate>true</AllowHardTerminate>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <Enabled>true</Enabled>
    <Hidden>true</Hidden>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>7</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>"{exe}"</Command>
    </Exec>
  </Actions>
</Task>
"#,
        user = xml_escape(user),
        exe = xml_escape(helper_exe),
    )
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn sample_frame() -> Frame {
        let mut values = Values::default();
        values.measured(SensorId::CpuTemp, 61.5);
        values.measured(SensorId::CpuFan, 1180.0);
        values.set(SensorId::PowerTotal, 212.25, Quality::Estimated);
        Frame {
            seq: 42,
            helper_pid: 0x1234,
            heartbeat_ms: 0x0102_0304_0506_0708,
            flags: 3,
            values,
        }
    }

    /// Golden vector, mirrored in the helper's xUnit tests. If this changes,
    /// bump VERSION and change both sides.
    const GOLDEN_HEADER_HEX: &str = "53444857010003002a0000003412000008070605040302010300000000000000";
    const GOLDEN_ENTRIES_HEX: &str = "000000000000764203000000008093440b00010000405443";

    /// `Config { interval_ms: 1000, wanted: COVERS }`, also checked by the helper.
    const CONTROL_GOLDEN_HEX: &str = "53440101e8030000f908000000000000";

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn golden_vector() {
        let b = encode(&sample_frame());
        assert_eq!(hex(&b[..32]), GOLDEN_HEADER_HEX);
        assert_eq!(hex(&b[32..56]), GOLDEN_ENTRIES_HEX);
        assert!(b[56..].iter().all(|x| *x == 0));
    }

    #[test]
    fn round_trip() {
        let f = sample_frame();
        assert_eq!(decode(&encode(&f)), Ok(f));
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(decode(&[0u8; FRAME_LEN]), Err(DecodeError::Empty));
        let mut b = encode(&sample_frame());
        b[0] = 0;
        assert!(matches!(decode(&b), Err(DecodeError::BadMagic(_))));
        let mut b = encode(&sample_frame());
        b[4] = 9;
        assert_eq!(decode(&b), Err(DecodeError::UnsupportedVersion(9)));
        let mut b = encode(&sample_frame());
        b[8] = 43;
        assert_eq!(decode(&b), Err(DecodeError::Torn));
    }

    #[test]
    fn unknown_ids_and_nan_are_skipped() {
        let mut b = encode(&sample_frame());
        // Entry 0: unknown id 999.
        b[HEADER_LEN..HEADER_LEN + 2].copy_from_slice(&999u16.to_le_bytes());
        // Entry 1: NaN.
        b[HEADER_LEN + 12..HEADER_LEN + 16].copy_from_slice(&f32::NAN.to_le_bytes());
        let f = decode(&b).unwrap();
        assert_eq!(f.values.get(SensorId::CpuTemp), None);
        assert_eq!(f.values.get(SensorId::CpuFan), None);
        assert_eq!(
            f.values.get(SensorId::PowerTotal),
            Some((212.25, Quality::Estimated))
        );
    }

    #[test]
    fn count_is_capped() {
        let mut b = encode(&sample_frame());
        b[6..8].copy_from_slice(&u16::MAX.to_le_bytes());
        assert!(decode(&b).is_ok(), "count beyond 64 must not read past the frame");
    }

    /// A region whose writer can be made to move between the two seq reads.
    struct Fake {
        frame: [u8; FRAME_LEN],
        seqs: Vec<u32>,
        call: Cell<usize>,
    }

    impl Region for Fake {
        fn load_seq(&self) -> u32 {
            let i = self.call.get();
            self.call.set(i + 1);
            self.seqs[i.min(self.seqs.len() - 1)]
        }
        fn copy(&self, out: &mut [u8; FRAME_LEN]) {
            *out = self.frame;
        }
    }

    #[test]
    fn seqlock_accepts_a_stable_read() {
        let r = Fake {
            frame: encode(&sample_frame()),
            seqs: vec![42, 42],
            call: Cell::new(0),
        };
        assert!(read(&r).is_ok());
    }

    #[test]
    fn seqlock_retries_then_succeeds() {
        // Writer active (odd), then moved during copy, then stable.
        let r = Fake {
            frame: encode(&sample_frame()),
            seqs: vec![41, 42, 44, 44, 44],
            call: Cell::new(0),
        };
        assert!(read(&r).is_ok());
    }

    #[test]
    fn seqlock_gives_up_after_three_attempts() {
        let r = Fake {
            frame: encode(&sample_frame()),
            seqs: vec![1, 3, 5, 7, 9, 11],
            call: Cell::new(0),
        };
        assert_eq!(read(&r), Err(DecodeError::Torn));
    }

    #[test]
    fn staleness() {
        let f = Frame {
            heartbeat_ms: 10_000,
            ..Frame::default()
        };
        assert!(is_fresh(&f, 13_999, 1000));
        assert!(is_fresh(&f, 14_000, 1000));
        assert!(!is_fresh(&f, 14_001, 1000));
        assert!(is_fresh(&f, 5_000, 1000), "clock behind the helper is not stale");
    }

    #[test]
    fn control_round_trip_and_golden() {
        let c = Control::Config {
            interval_ms: 1000,
            wanted: COVERS,
        };
        let b = c.encode();
        assert_eq!(hex(&b), CONTROL_GOLDEN_HEX);
        assert_eq!(Control::decode(&b), Some(c));
        assert_eq!(Control::decode(&Control::Bye.encode()), Some(Control::Bye));
        let mut bad = b;
        bad[0] = 0;
        assert_eq!(Control::decode(&bad), None);
    }

    #[test]
    fn task_xml_escapes_and_contains_the_essentials() {
        let xml = task_xml(
            r"PC\R&D",
            r"C:\Apps\Serenity <Dock>\hwhelper\SerenityDock.HwHelper.exe",
        );
        assert!(xml.contains(r"<UserId>PC\R&amp;D</UserId>"));
        assert!(xml.contains("&lt;Dock&gt;"));
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
        assert!(xml.contains("<DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>"));
    }

    #[test]
    fn pipe_names_differ_per_session() {
        assert_eq!(pipe_name(1), r"\\.\pipe\SerenityDock.HwHelper.1");
        assert_ne!(pipe_name(1), pipe_name(2));
    }
}
