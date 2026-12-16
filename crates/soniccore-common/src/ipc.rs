use crate::config::SonicCoreConfig;
use crate::presets::AudioPreset;
use crate::{AudioSessionInfo, ChannelId, HotkeyAction, LiveTelemetry, VirtualEndpoint};
use anyhow::{bail, Context};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, ERROR_PIPE_BUSY,
    ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, INVALID_HANDLE_VALUE,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FlushFileBuffers, ReadFile, WriteFile, FILE_FLAGS_AND_ATTRIBUTES,
    FILE_SHARE_NONE, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, SetNamedPipeHandleState,
    WaitNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

pub const IPC_PIPE_NAME: &str = r"\\.\pipe\SonicCoreSvc";
const PIPE_BUFFER_SIZE: u32 = 262_144;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcRequest {
    Ping,
    GetState,
    UpdateConfig(SonicCoreConfig),
    ApplyPreset {
        channel: ChannelId,
        preset_id: String,
    },
    SaveUserPreset(AudioPreset),
    DeleteUserPreset(String),
    ToggleFavorite {
        channel: ChannelId,
        preset_id: String,
    },
    RouteApp {
        pid: u32,
        exe_name: String,
        target: Option<VirtualEndpoint>,
        pin_rule: bool,
    },
    SyncUserSessions(Vec<AudioSessionInfo>),
    SetVirtualDefaults,
    ExecuteHotkey(HotkeyAction),
    PlayTestSample {
        channel: ChannelId,
        sample_id: Option<String>,
    },
    ToggleMicLoopback {
        start_recording: bool,
        play_recording: bool,
    },
    TriggerAutoGateCalibration(ChannelId),
    RefreshDevices,
    ShutdownService,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum IpcResponse {
    Pong,
    State {
        config: Box<SonicCoreConfig>,
        telemetry: Box<LiveTelemetry>,
    },
    Ack,
    Error(String),
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn write_framed<T: Serialize>(handle: HANDLE, msg: &T) -> anyhow::Result<()> {
    let payload = serde_json::to_vec(msg).context("serialize ipc message")?;
    let len_bytes = (payload.len() as u32).to_le_bytes();
    let mut packet = Vec::with_capacity(4 + payload.len());
    packet.extend_from_slice(&len_bytes);
    packet.extend_from_slice(&payload);

    let mut written = 0_u32;
    unsafe {
        WriteFile(handle, Some(&packet), Some(&mut written), None)
            .context("WriteFile to named pipe")?;
        let _ = FlushFileBuffers(handle);
    }
    Ok(())
}

fn read_exact_pipe(handle: HANDLE, buf: &mut [u8], label: &str) -> anyhow::Result<()> {
    let mut offset = 0;
    while offset < buf.len() {
        let mut n = 0_u32;
        unsafe {
            ReadFile(handle, Some(&mut buf[offset..]), Some(&mut n), None)
                .with_context(|| format!("ReadFile {label} from named pipe"))?;
        }
        if n == 0 {
            bail!("EOF during IPC {label} read");
        }
        offset += n as usize;
    }
    Ok(())
}

fn read_framed<T: for<'de> Deserialize<'de>>(handle: HANDLE) -> anyhow::Result<T> {
    let mut len_buf = [0_u8; 4];
    read_exact_pipe(handle, &mut len_buf, "length")?;
    let total_len = u32::from_le_bytes(len_buf) as usize;
    if total_len == 0 || total_len > 16 * 1024 * 1024 {
        bail!("invalid IPC payload length: {total_len}");
    }

    let mut payload = vec![0_u8; total_len];
    read_exact_pipe(handle, &mut payload, "payload")?;

    let parsed = serde_json::from_slice::<T>(&payload).context("deserialize IPC payload")?;
    Ok(parsed)
}

pub struct IpcPipeServer {
    handle: HANDLE,
}

unsafe impl Send for IpcPipeServer {}

impl IpcPipeServer {
    pub fn create_next() -> anyhow::Result<Self> {
        let pipe_name = to_wide(IPC_PIPE_NAME);
        // Grant System, Admins, and Interactive Users RW access to pipe
        let sddl = to_wide("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)");
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let mut sa = SECURITY_ATTRIBUTES::default();
        let has_sd = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut sd,
                None,
            )
            .is_ok()
        };
        if has_sd {
            sa.nLength = std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32;
            sa.lpSecurityDescriptor = sd.0;
            sa.bInheritHandle = false.into();
        }

        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(pipe_name.as_ptr()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                PIPE_UNLIMITED_INSTANCES,
                PIPE_BUFFER_SIZE,
                PIPE_BUFFER_SIZE,
                5000,
                if has_sd { Some(&sa) } else { None },
            )
        };

        if has_sd && !sd.0.is_null() {
            unsafe {
                let _ = LocalFree(Some(HLOCAL(sd.0)));
            }
        }

        if handle == INVALID_HANDLE_VALUE {
            bail!("CreateNamedPipeW failed");
        }
        Ok(Self { handle })
    }

    /// Blocks cleanly in the kernel until a client connects to this pipe instance.
    pub fn wait_for_client(&self) -> anyhow::Result<()> {
        let ok = unsafe { ConnectNamedPipe(self.handle, None) };
        if let Err(e) = ok {
            let err = unsafe { GetLastError() };
            if err != ERROR_PIPE_CONNECTED {
                return Err(e.into());
            }
        }
        Ok(())
    }

    /// Serves an already-connected client until disconnect.
    pub fn serve_connected<F>(&self, mut handler: F) -> anyhow::Result<()>
    where
        F: FnMut(IpcRequest) -> IpcResponse,
    {
        loop {
            match read_framed::<IpcRequest>(self.handle) {
                Ok(req) => {
                    let resp = handler(req);
                    if write_framed(self.handle, &resp).is_err() {
                        break;
                    }
                }
                Err(_) => break,
            }
        }

        unsafe {
            let _ = DisconnectNamedPipe(self.handle);
        }
        Ok(())
    }

    pub fn accept_and_serve<F>(&self, handler: F) -> anyhow::Result<()>
    where
        F: FnMut(IpcRequest) -> IpcResponse,
    {
        self.wait_for_client()?;
        self.serve_connected(handler)
    }
}

/// Wakes a blocked `wait_for_client()` call on shutdown so the service exits cleanly.
pub fn wake_ipc_server() {
    let pipe_name = to_wide(IPC_PIPE_NAME);
    if let Ok(h) = unsafe {
        CreateFileW(
            PCWSTR(pipe_name.as_ptr()),
            0x8000_0000 | 0x4000_0000,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
    } {
        unsafe {
            let _ = CloseHandle(h);
        }
    }
}

impl Drop for IpcPipeServer {
    fn drop(&mut self) {
        if self.handle != INVALID_HANDLE_VALUE && !self.handle.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

pub fn send_ipc_request(req: &IpcRequest) -> anyhow::Result<IpcResponse> {
    let pipe_name = to_wide(IPC_PIPE_NAME);
    const GENERIC_RW: u32 = 0x8000_0000 | 0x4000_0000;

    let mut attempts = 0;
    let handle = loop {
        let h = unsafe {
            CreateFileW(
                PCWSTR(pipe_name.as_ptr()),
                GENERIC_RW,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
        };
        match h {
            Ok(valid) => break valid,
            Err(e) => {
                let err = unsafe { GetLastError() };
                if err == ERROR_PIPE_BUSY && attempts < 5 {
                    attempts += 1;
                    unsafe {
                        let _ = WaitNamedPipeW(PCWSTR(pipe_name.as_ptr()), 500);
                    }
                    continue;
                }
                return Err(e.into());
            }
        }
    };

    let mode = PIPE_READMODE_BYTE;
    unsafe {
        let _ = SetNamedPipeHandleState(handle, Some(&mode), None, None);
    }

    let result = (|| -> anyhow::Result<IpcResponse> {
        write_framed(handle, req)?;
        read_framed(handle)
    })();

    unsafe {
        let _ = CloseHandle(handle);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_pipe_framing_roundtrip_large_payload() {
        let pipe_name = format!(r"\\.\pipe\SonicCoreTest_{}", std::process::id());
        let wide = to_wide(&pipe_name);
        let server = unsafe {
            CreateNamedPipeW(
                PCWSTR(wide.as_ptr()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                1,
                PIPE_BUFFER_SIZE,
                PIPE_BUFFER_SIZE,
                5000,
                None,
            )
        };
        assert_ne!(server, INVALID_HANDLE_VALUE);

        let srv_handle_raw = server.0 as usize;
        let t = std::thread::spawn(move || {
            let srv = HANDLE(srv_handle_raw as *mut core::ffi::c_void);
            unsafe {
                let _ = ConnectNamedPipe(srv, None);
            }
            let req = read_framed::<IpcRequest>(srv).expect("server read_framed");
            assert!(matches!(req, IpcRequest::GetState));
            let resp = IpcResponse::State {
                config: Box::new(SonicCoreConfig::default()),
                telemetry: Box::new(LiveTelemetry::default()),
            };
            write_framed(srv, &resp).expect("server write_framed");
            unsafe {
                let _ = DisconnectNamedPipe(srv);
                let _ = CloseHandle(srv);
            }
        });

        let client = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                0x8000_0000 | 0x4000_0000,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
            .expect("client CreateFileW")
        };
        write_framed(client, &IpcRequest::GetState).expect("client write_framed");
        let resp: IpcResponse = read_framed(client).expect("client read_framed");
        assert!(matches!(resp, IpcResponse::State { .. }));
        unsafe {
            let _ = CloseHandle(client);
        }
        t.join().expect("server thread");
    }
}
