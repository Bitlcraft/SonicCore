use crossbeam_channel::{Receiver, Sender};
use soniccore_common::{HotkeyAction, HotkeyBinding};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostMessageW,
    RegisterClassW, TranslateMessage, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE,
    WM_APP, WM_HOTKEY, WM_QUIT, WNDCLASSW,
};

const WM_SONIC_RELOAD_HOTKEYS: u32 = WM_APP + 10;

pub struct HotkeyManager {
    desired: Arc<Mutex<Vec<HotkeyBinding>>>,
    hwnd_raw: Arc<Mutex<isize>>,
}

impl HotkeyManager {
    pub fn start(initial: Vec<HotkeyBinding>) -> (Self, Receiver<HotkeyAction>) {
        let (tx, rx) = crossbeam_channel::unbounded();
        let desired = Arc::new(Mutex::new(initial));
        let hwnd_raw = Arc::new(Mutex::new(0_isize));

        let desired_clone = Arc::clone(&desired);
        let hwnd_clone = Arc::clone(&hwnd_raw);

        std::thread::Builder::new()
            .name("soniccore-hotkeys".into())
            .spawn(move || run_hotkey_loop(desired_clone, hwnd_clone, tx))
            .ok();

        (Self { desired, hwnd_raw }, rx)
    }

    pub fn update_bindings(&self, bindings: Vec<HotkeyBinding>) {
        if let Ok(mut guard) = self.desired.lock() {
            *guard = bindings;
        }
        if let Ok(raw) = self.hwnd_raw.lock() {
            if *raw != 0 {
                unsafe {
                    let _ = PostMessageW(Some(HWND(*raw as *mut _)), WM_SONIC_RELOAD_HOTKEYS, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        if let Ok(raw) = self.hwnd_raw.lock() {
            if *raw != 0 {
                unsafe {
                    let _ = PostMessageW(Some(HWND(*raw as *mut _)), WM_QUIT, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn run_hotkey_loop(
    desired: Arc<Mutex<Vec<HotkeyBinding>>>,
    hwnd_raw: Arc<Mutex<isize>>,
    tx: Sender<HotkeyAction>,
) {
    let class_name: Vec<u16> = "SonicCoreHotkeyMsgWin\0".encode_utf16().collect();
    let hinst = unsafe { GetModuleHandleW(None).unwrap_or_default() };

    let wc = WNDCLASSW {
        lpfnWndProc: Some(wnd_proc),
        hInstance: hinst.into(),
        lpszClassName: windows::core::PCWSTR(class_name.as_ptr()),
        ..Default::default()
    };
    unsafe { RegisterClassW(&wc) };

    let Ok(hwnd) = (unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            windows::core::PCWSTR(class_name.as_ptr()),
            windows::core::PCWSTR(class_name.as_ptr()),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(hinst.into()),
            None,
        )
    }) else {
        return;
    };

    if let Ok(mut g) = hwnd_raw.lock() {
        *g = hwnd.0 as isize;
    }

    let mut id_map: HashMap<i32, HotkeyAction> = HashMap::new();
    apply_registrations(hwnd, &desired, &mut id_map);

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        if msg.message == WM_HOTKEY {
            let id = msg.wParam.0 as i32;
            if let Some(&action) = id_map.get(&id) {
                let _ = tx.send(action);
            }
        } else if msg.message == WM_SONIC_RELOAD_HOTKEYS {
            apply_registrations(hwnd, &desired, &mut id_map);
        } else {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    for id in id_map.keys() {
        unsafe {
            let _ = UnregisterHotKey(Some(hwnd), *id);
        }
    }
}

fn apply_registrations(
    hwnd: HWND,
    desired: &Arc<Mutex<Vec<HotkeyBinding>>>,
    id_map: &mut HashMap<i32, HotkeyAction>,
) {
    for id in id_map.keys() {
        unsafe {
            let _ = UnregisterHotKey(Some(hwnd), *id);
        }
    }
    id_map.clear();

    let Ok(bindings) = desired.lock() else {
        return;
    };

    for (idx, b) in bindings.iter().enumerate() {
        if b.vk_code == 0 {
            continue;
        }
        let mut mods = MOD_NOREPEAT;
        if b.modifiers & 1 != 0 {
            mods |= MOD_ALT;
        }
        if b.modifiers & 2 != 0 {
            mods |= MOD_CONTROL;
        }
        if b.modifiers & 4 != 0 {
            mods |= MOD_SHIFT;
        }
        if b.modifiers & 8 != 0 {
            mods |= MOD_WIN;
        }
        let id = (idx + 1) as i32;
        if unsafe { RegisterHotKey(Some(hwnd), id, HOT_KEY_MODIFIERS(mods.0), b.vk_code) }.is_ok() {
            id_map.insert(id, b.action);
        }
    }
}
