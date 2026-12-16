use anyhow::Context;
use soniccore_common::shm::{
    SonicCoreExchangeRequest, SonicCoreExchangeResponse, SonicCoreStatusResponse,
    IOCTL_SONICCORE_EXCHANGE_AUDIO, IOCTL_SONICCORE_GET_STATUS, SONICCORE_ABI_VERSION,
    SONICCORE_USER_DEVICE_PATH,
};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;

pub struct DriverClient {
    handle: HANDLE,
}

unsafe impl Send for DriverClient {}

impl DriverClient {
    pub fn open() -> anyhow::Result<Self> {
        let wide: Vec<u16> = OsStr::new(SONICCORE_USER_DEVICE_PATH)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        const GENERIC_RW: u32 = 0x8000_0000 | 0x4000_0000;

        let handle = unsafe {
            CreateFileW(
                PCWSTR(wide.as_ptr()),
                GENERIC_RW,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
            .context("Open \\\\.\\SonicCoreVad driver device")?
        };

        if handle == INVALID_HANDLE_VALUE || handle.is_invalid() {
            anyhow::bail!("Invalid handle opening SonicCoreVad");
        }

        let client = Self { handle };
        let status = client.get_status()?;
        let abi = status.abi_version;
        if abi != SONICCORE_ABI_VERSION {
            anyhow::bail!("SonicCoreVad ABI mismatch: got {abi}, expected {SONICCORE_ABI_VERSION}");
        }
        Ok(client)
    }

    pub fn get_status(&self) -> anyhow::Result<SonicCoreStatusResponse> {
        let mut resp = SonicCoreStatusResponse::default();
        let mut returned = 0_u32;
        unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_SONICCORE_GET_STATUS,
                None,
                0,
                Some(&mut resp as *mut _ as *mut core::ffi::c_void),
                std::mem::size_of::<SonicCoreStatusResponse>() as u32,
                Some(&mut returned),
                None,
            )
            .context("IOCTL_SONICCORE_GET_STATUS")?;
        }
        Ok(resp)
    }

    pub fn exchange_audio(
        &self,
        req: &SonicCoreExchangeRequest,
        resp: &mut SonicCoreExchangeResponse,
    ) -> anyhow::Result<()> {
        let mut returned = 0_u32;
        unsafe {
            DeviceIoControl(
                self.handle,
                IOCTL_SONICCORE_EXCHANGE_AUDIO,
                Some(req as *const _ as *const core::ffi::c_void),
                std::mem::size_of::<SonicCoreExchangeRequest>() as u32,
                Some(resp as *mut _ as *mut core::ffi::c_void),
                std::mem::size_of::<SonicCoreExchangeResponse>() as u32,
                Some(&mut returned),
                None,
            )
            .context("IOCTL_SONICCORE_EXCHANGE_AUDIO")?;
        }
        Ok(())
    }
}

impl Drop for DriverClient {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}
