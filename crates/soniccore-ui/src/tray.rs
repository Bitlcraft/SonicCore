use soniccore_common::i18n::texts;
use soniccore_common::Language;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    ToggleMiniMixer,
    OpenMainWindow,
    ToggleMasterMute,
    ToggleMicMute,
    Quit,
}

pub struct TrayController {
    _tray: TrayIcon,
    id_open: tray_icon::menu::MenuId,
    id_master_mute: tray_icon::menu::MenuId,
    id_mic_mute: tray_icon::menu::MenuId,
    id_quit: tray_icon::menu::MenuId,
}

impl TrayController {
    pub fn create(lang: Language) -> anyhow::Result<Self> {
        let t = texts(lang);
        let menu = Menu::new();
        let item_open = MenuItem::new(t.open_mixer, true, None);
        let item_master = MenuItem::new("Master Mute", true, None);
        let item_mic = MenuItem::new("Mic Mute", true, None);
        let item_quit = MenuItem::new(t.quit_app, true, None);

        let id_open = item_open.id().clone();
        let id_master_mute = item_master.id().clone();
        let id_mic_mute = item_mic.id().clone();
        let id_quit = item_quit.id().clone();

        menu.append_items(&[
            &item_open,
            &PredefinedMenuItem::separator(),
            &item_master,
            &item_mic,
            &PredefinedMenuItem::separator(),
            &item_quit,
        ])?;

        let icon = build_soniccore_rgba_icon();
        let tray = TrayIconBuilder::new()
            .with_tooltip("SonicCore Audio")
            .with_icon(icon)
            .with_menu(Box::new(menu))
            .with_menu_on_left_click(false)
            .build()?;

        Ok(Self {
            _tray: tray,
            id_open,
            id_master_mute,
            id_mic_mute,
            id_quit,
        })
    }

    pub fn poll_actions(&self) -> Vec<TrayAction> {
        let mut actions = Vec::new();
        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            match ev {
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    ..
                } => actions.push(TrayAction::ToggleMiniMixer),
                TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                } => actions.push(TrayAction::OpenMainWindow),
                _ => {}
            }
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == self.id_open {
                actions.push(TrayAction::OpenMainWindow);
            } else if ev.id == self.id_master_mute {
                actions.push(TrayAction::ToggleMasterMute);
            } else if ev.id == self.id_mic_mute {
                actions.push(TrayAction::ToggleMicMute);
            } else if ev.id == self.id_quit {
                actions.push(TrayAction::Quit);
            }
        }
        actions
    }
}

fn build_soniccore_rgba_icon() -> Icon {
    const SIZE: usize = 32;
    let mut rgba = vec![0_u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let idx = (y * SIZE + x) * 4;
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let r = (dx * dx + dy * dy).sqrt();
            if r <= 14.5 {
                // Dark slate circle with teal-indigo soundbar wave in center
                let mut col = [24_u8, 29, 38, 255];
                if r >= 12.2 {
                    col = [20, 224, 168, 255]; // Teal outer ring
                } else {
                    // 3 vertical EQ bars
                    let bar = ((x as i32 - 9).abs() <= 1 && (y as i32 - 16).abs() <= 4)
                        || ((x as i32 - 15).abs() <= 1 && (y as i32 - 16).abs() <= 7)
                        || ((x as i32 - 21).abs() <= 1 && (y as i32 - 16).abs() <= 5);
                    if bar {
                        col = [91, 124, 250, 255];
                    }
                }
                rgba[idx..idx + 4].copy_from_slice(&col);
            }
        }
    }
    Icon::from_rgba(rgba, SIZE as u32, SIZE as u32).expect("valid 32x32 icon")
}
