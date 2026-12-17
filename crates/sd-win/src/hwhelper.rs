//! App side of the hardware helper: owns the shared memory and the control
//! pipe, starts the helper through Task Scheduler, and reads its values.
//! The wire format lives in `sd_sensors::helper`.

use std::os::windows::process::CommandExt;
use std::sync::atomic::{AtomicU32, Ordering, fence};
use std::time::{Duration, Instant};

use sd_core::sensor::SensorSet;
use sd_sensors::helper::{self, Control, DecodeError, FRAME_LEN, Region};
use sd_sensors::{Provider, ProviderError, Source, Values};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_INCOMPLETE, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE,
    WAIT_OBJECT_0,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_OUTBOUND, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Memory::{
    CreateFileMappingW, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, MapViewOfFile, PAGE_READWRITE,
    UnmapViewOfFile,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
    PIPE_WAIT,
};
use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
use windows::Win32::System::SystemInformation::GetTickCount64;
use windows::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, WaitForSingleObject};
use windows::core::PCWSTR;

use crate::wide;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// First retry after a failed launch; doubles up to `LAUNCH_MAX_BACKOFF`.
const LAUNCH_BACKOFF: Duration = Duration::from_secs(30);
const LAUNCH_MAX_BACKOFF: Duration = Duration::from_secs(600);
/// How long a control write may take before the pipe counts as broken.
const WRITE_TIMEOUT_MS: u32 = 200;

fn session_id() -> u32 {
    let mut session = 0u32;
    // SAFETY: `session` is a valid out-parameter for our own process id.
    let _ = unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
    session
}

fn now_ms() -> u64 {
    // SAFETY: no arguments.
    unsafe { GetTickCount64() }
}

/// The shared memory section, created by us and written by the helper.
struct Mapping {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}

// SAFETY: the handle and view are plain process-wide resources. The mapping
// is owned by the provider and only used on the sensor thread.
unsafe impl Send for Mapping {}

impl Mapping {
    fn create(name: &str) -> windows::core::Result<Mapping> {
        let name = wide(name);
        // SAFETY: pagefile-backed section of SHM_SIZE bytes with the default
        // security of our token, so the elevated helper of the same user may
        // open it. `name` outlives the call.
        let handle = unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                None,
                PAGE_READWRITE,
                0,
                helper::SHM_SIZE as u32,
                PCWSTR(name.as_ptr()),
            )?
        };
        // SAFETY: a read view over the whole section we just created.
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ, 0, 0, helper::SHM_SIZE) };
        if view.Value.is_null() {
            let e = windows::core::Error::from_thread();
            // SAFETY: closing the handle we own.
            let _ = unsafe { CloseHandle(handle) };
            return Err(e);
        }
        Ok(Mapping { handle, view })
    }
}

impl Region for Mapping {
    fn load_seq(&self) -> u32 {
        // SAFETY: the view is at least SHM_SIZE bytes, page aligned, so the
        // u32 at SEQ_OFFSET (a multiple of 4) is aligned and in bounds. The
        // helper only ever changes it with interlocked operations.
        let seq = unsafe {
            &*(self
                .view
                .Value
                .cast::<u8>()
                .add(helper::SEQ_OFFSET)
                .cast::<AtomicU32>())
        };
        seq.load(Ordering::Acquire)
    }

    fn copy(&self, out: &mut [u8; FRAME_LEN]) {
        // SAFETY: the view holds at least FRAME_LEN readable bytes. The read
        // races with the writer by design; a volatile read keeps the compiler
        // from assuming the memory is stable, and the seqlock check in
        // `helper::read` discards torn copies.
        *out = unsafe { std::ptr::read_volatile(self.view.Value.cast::<[u8; FRAME_LEN]>()) };
        fence(Ordering::Acquire);
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        // SAFETY: unmapping our own view and closing our own handle, once.
        unsafe {
            let _ = UnmapViewOfFile(self.view);
            let _ = CloseHandle(self.handle);
        }
    }
}

/// Outbound overlapped pipe server with one instance.
struct Pipe {
    handle: HANDLE,
    connect_event: HANDLE,
    write_event: HANDLE,
    // Boxed so the address the kernel holds stays put while I/O is pending.
    connect_ov: Box<OVERLAPPED>,
    write_ov: Box<OVERLAPPED>,
    connecting: bool,
    connected: bool,
}

// SAFETY: as for `Mapping`; used only on the sensor thread.
unsafe impl Send for Pipe {}

impl Pipe {
    fn create(name: &str) -> windows::core::Result<Pipe> {
        let name_w = wide(name);
        // SAFETY: a single-instance local pipe; FIRST_PIPE_INSTANCE fails if
        // another process already owns the name, so nobody can sit in front
        // of us. The default DACL allows our user, which includes the
        // helper running elevated as the same user.
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(name_w.as_ptr()),
                PIPE_ACCESS_OUTBOUND | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                1024,
                1024,
                0,
                None,
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(windows::core::Error::from_thread());
        }
        // SAFETY: unnamed manual-reset events, owned by the returned value.
        let events = unsafe {
            (
                CreateEventW(None, true, false, None),
                CreateEventW(None, true, false, None),
            )
        };
        let (connect_event, write_event) = match events {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => {
                // SAFETY: closing whatever was created.
                unsafe {
                    let _ = CloseHandle(handle);
                    if let Ok(h) = a {
                        let _ = CloseHandle(h);
                    }
                    if let Ok(h) = b {
                        let _ = CloseHandle(h);
                    }
                }
                return Err(windows::core::Error::from_thread());
            }
        };
        let mut pipe = Pipe {
            handle,
            connect_event,
            write_event,
            connect_ov: Box::default(),
            write_ov: Box::default(),
            connecting: false,
            connected: false,
        };
        pipe.listen();
        Ok(pipe)
    }

    /// Start waiting for the helper to connect.
    fn listen(&mut self) {
        *self.connect_ov = OVERLAPPED {
            hEvent: self.connect_event,
            ..Default::default()
        };
        // SAFETY: the overlapped structure lives in a Box owned by `self` and
        // outlives the operation (Drop cancels and waits for it).
        match unsafe { ConnectNamedPipe(self.handle, Some(&mut *self.connect_ov)) } {
            Ok(()) => self.connected = true,
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => self.connected = true,
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => self.connecting = true,
            Err(e) => tracing::warn!(error = %e, "helper pipe: ConnectNamedPipe failed"),
        }
    }

    /// Check whether a pending connection completed.
    fn poll(&mut self) -> bool {
        if self.connecting {
            let mut n = 0u32;
            // SAFETY: querying our own pending operation without waiting.
            match unsafe { GetOverlappedResult(self.handle, &*self.connect_ov, &mut n, false) } {
                Ok(()) => {
                    self.connecting = false;
                    self.connected = true;
                }
                Err(e) if e.code() == ERROR_IO_INCOMPLETE.to_hresult() => {}
                Err(_) => {
                    self.connecting = false;
                    self.reset();
                }
            }
        }
        self.connected
    }

    fn send(&mut self, msg: Control) -> bool {
        if !self.connected {
            return false;
        }
        let bytes = msg.encode();
        *self.write_ov = OVERLAPPED {
            hEvent: self.write_event,
            ..Default::default()
        };
        // SAFETY: `bytes` and the overlapped structure stay alive until the
        // write completes or is cancelled below, before this function returns.
        let ok = unsafe {
            match WriteFile(self.handle, Some(&bytes), None, Some(&mut *self.write_ov)) {
                Ok(()) => true,
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                    if WaitForSingleObject(self.write_event, WRITE_TIMEOUT_MS) == WAIT_OBJECT_0 {
                        let mut n = 0u32;
                        GetOverlappedResult(self.handle, &*self.write_ov, &mut n, false).is_ok()
                    } else {
                        let _ = CancelIoEx(self.handle, Some(&*self.write_ov));
                        let mut n = 0u32;
                        let _ = GetOverlappedResult(self.handle, &*self.write_ov, &mut n, true);
                        false
                    }
                }
                Err(_) => false,
            }
        };
        if !ok {
            tracing::info!("hardware helper disconnected");
            self.reset();
        }
        ok
    }

    /// Drop the current client and listen again.
    fn reset(&mut self) {
        // SAFETY: disconnecting our own pipe instance.
        let _ = unsafe { DisconnectNamedPipe(self.handle) };
        self.connected = false;
        self.listen();
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        // SAFETY: cancel and wait for any pending connect so the kernel no
        // longer references the boxed OVERLAPPED, then close our handles.
        // No DisconnectNamedPipe here: it throws away data the helper has not
        // read yet (the goodbye). Closing the handle keeps that data readable
        // and the helper then sees the pipe end.
        unsafe {
            if self.connecting {
                let _ = CancelIoEx(self.handle, Some(&*self.connect_ov));
                let mut n = 0u32;
                let _ = GetOverlappedResult(self.handle, &*self.connect_ov, &mut n, true);
            }
            let _ = CloseHandle(self.handle);
            let _ = CloseHandle(self.connect_event);
            let _ = CloseHandle(self.write_event);
        }
    }
}

/// Start the helper's scheduled task. Returns false if Task Scheduler
/// refused (usually: not installed).
fn launch() -> bool {
    match std::process::Command::new("schtasks.exe")
        .args(["/Run", "/TN", helper::TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
    {
        Ok(s) => s.success(),
        Err(e) => {
            tracing::warn!(error = %e, "could not run schtasks.exe");
            false
        }
    }
}

/// The hardware helper as a link in the sensor chain.
pub struct HelperBridge {
    shm_name: String,
    pipe_name: String,
    mapping: Option<Mapping>,
    pipe: Option<Pipe>,
    interval_ms: u32,
    /// What the helper was last told.
    sent: Option<(u32, SensorSet)>,
    next_launch: Option<Instant>,
    backoff: Duration,
    told_missing: bool,
    told_connected: bool,
}

impl std::fmt::Debug for HelperBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HelperBridge")
            .field("connected", &self.pipe.as_ref().is_some_and(|p| p.connected))
            .field("sent", &self.sent)
            .finish()
    }
}

impl Default for HelperBridge {
    fn default() -> Self {
        HelperBridge::new()
    }
}

impl HelperBridge {
    pub fn new() -> HelperBridge {
        HelperBridge::with_names(helper::SHM_NAME.to_owned(), helper::pipe_name(session_id()))
    }

    /// A bridge on other object names. Tests use their own, so they never
    /// meet a running app or helper (which keep the real names alive).
    fn with_names(shm_name: String, pipe_name: String) -> HelperBridge {
        HelperBridge {
            shm_name,
            pipe_name,
            mapping: None,
            pipe: None,
            interval_ms: 1000,
            sent: None,
            next_launch: None,
            backoff: LAUNCH_BACKOFF,
            told_missing: false,
            told_connected: false,
        }
    }

    fn open(&mut self) -> Result<(), ProviderError> {
        if self.mapping.is_none() {
            self.mapping = Some(
                Mapping::create(&self.shm_name)
                    .map_err(|e| ProviderError::Unavailable(format!("shared memory: {e}")))?,
            );
        }
        if self.pipe.is_none() {
            let name = &self.pipe_name;
            self.pipe = Some(
                Pipe::create(name).map_err(|e| ProviderError::Unavailable(format!("pipe {name}: {e}")))?,
            );
        }
        Ok(())
    }

    fn maybe_launch(&mut self) {
        let now = Instant::now();
        if self.next_launch.is_some_and(|t| now < t) {
            return;
        }
        if launch() {
            tracing::info!("starting the hardware helper");
            self.backoff = LAUNCH_BACKOFF;
        } else {
            if !self.told_missing {
                tracing::info!(
                    "hardware helper not installed; run `serenitydock --install-helper` for CPU temperature, fans and power"
                );
                self.told_missing = true;
            }
            self.backoff = (self.backoff * 2).min(LAUNCH_MAX_BACKOFF);
        }
        self.next_launch = Some(now + self.backoff);
    }

    fn configure(&mut self, wanted: SensorSet) {
        let config = (self.interval_ms, wanted);
        if self.sent == Some(config) {
            return;
        }
        let Some(pipe) = self.pipe.as_mut() else { return };
        if pipe.send(Control::Config {
            interval_ms: config.0,
            wanted: config.1,
        }) {
            self.sent = Some(config);
        } else {
            self.sent = None;
        }
    }
}

impl Provider for HelperBridge {
    fn source(&self) -> Source {
        Source::Lhm
    }

    fn covers(&self) -> SensorSet {
        helper::COVERS
    }

    fn sample(&mut self, wanted: SensorSet, out: &mut Values) -> Result<(), ProviderError> {
        self.open()?;
        let want = SensorSet::from_bits(wanted.bits() & helper::COVERS.bits());
        let connected = self.pipe.as_mut().is_some_and(Pipe::poll);
        if !connected {
            self.sent = None;
            self.told_connected = false;
            if !want.is_empty() {
                self.maybe_launch();
            }
            return Ok(());
        }
        if !self.told_connected {
            tracing::info!("hardware helper connected");
            self.told_connected = true;
        }
        self.configure(want);

        let Some(mapping) = self.mapping.as_ref() else {
            return Ok(());
        };
        match helper::read(mapping) {
            Ok(frame) if helper::is_fresh(&frame, now_ms(), self.interval_ms) => {
                for id in want.iter() {
                    if let Some((v, q)) = frame.values.get(id) {
                        out.set(id, v, q);
                    }
                }
                Ok(())
            }
            // Started but not written yet, or idle and not refreshed: no values.
            Ok(_) | Err(DecodeError::Empty) => Ok(()),
            Err(e) => Err(ProviderError::Transient(format!("{e:?}"))),
        }
    }

    /// Nothing on screen: tell the helper to stop reading hardware, but keep
    /// the connection so values are back instantly next time.
    fn release(&mut self) {
        if self.pipe.as_ref().is_some_and(|p| p.connected) {
            self.configure(SensorSet::EMPTY);
        }
    }

    fn set_interval(&mut self, interval: Duration) {
        self.interval_ms = interval.as_millis().clamp(250, 60_000) as u32;
    }
}

impl Drop for HelperBridge {
    fn drop(&mut self) {
        if let Some(pipe) = self.pipe.as_mut() {
            pipe.send(Control::Bye);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;

    use super::*;

    /// Object names of this test alone: never the real ones, which a
    /// running Serenity Dock or a helper still winding down may hold (a
    /// helper keeps the pipe instance and the section alive while its
    /// handles are open).
    fn names() -> (String, String) {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let id = format!("{}.{n}", std::process::id());
        (
            format!(r"Local\SerenityDock.Test.{id}"),
            format!(r"\\.\pipe\SerenityDock.Test.{id}"),
        )
    }

    fn test_bridge() -> (HelperBridge, String) {
        let (shm, pipe) = names();
        (HelperBridge::with_names(shm, pipe.clone()), pipe)
    }

    #[test]
    fn mapping_and_pipe_open_and_close_cleanly() {
        let (mut bridge, pipe) = test_bridge();
        assert!(bridge.open().is_ok());
        // Nothing has connected and the frame is empty.
        let mut out = Values::default();
        // Do not try to launch anything from a test: ask for nothing.
        assert!(bridge.sample(SensorSet::EMPTY, &mut out).is_ok());
        drop(bridge);
        // The name is free again for the next owner.
        let (shm, _) = names();
        let mut again = HelperBridge::with_names(shm, pipe);
        assert!(again.open().is_ok());
    }

    #[test]
    fn release_tells_the_helper_to_stop_at_once() {
        use std::io::Read;

        use sd_core::sensor::SensorId;

        let (mut bridge, pipe) = test_bridge();
        bridge.open().unwrap();
        // Stand in for the helper: connect to the control pipe as a reader.
        let mut client = std::fs::File::open(&pipe).unwrap();
        let mut buf = [0u8; helper::CONTROL_LEN];
        let read = |client: &mut std::fs::File, buf: &mut [u8; helper::CONTROL_LEN]| {
            client.read_exact(buf).unwrap();
            Control::decode(buf)
        };

        let want = SensorSet::EMPTY.with(SensorId::CpuTemp);
        let mut out = Values::default();
        bridge.sample(want, &mut out).unwrap();
        assert_eq!(
            read(&mut client, &mut buf),
            Some(Control::Config {
                interval_ms: 1000,
                wanted: want
            })
        );

        // Notch closed: the helper hears about it right away, not after the
        // idle timeout, and the connection stays up.
        bridge.release();
        assert_eq!(
            read(&mut client, &mut buf),
            Some(Control::Config {
                interval_ms: 1000,
                wanted: SensorSet::EMPTY
            })
        );

        // App closing: a goodbye, then the end of the pipe.
        drop(bridge);
        assert_eq!(read(&mut client, &mut buf), Some(Control::Bye));
        let mut rest = Vec::new();
        assert!(client.read_to_end(&mut rest).is_err() || rest.is_empty());
    }

    #[test]
    fn an_empty_frame_reads_as_empty() {
        let m = Mapping::create(&names().0).unwrap();
        assert_eq!(helper::read(&m), Err(DecodeError::Empty));
    }
}
