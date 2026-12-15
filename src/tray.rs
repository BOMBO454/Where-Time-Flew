use crate::{
    core::{midnight, now},
    platform::TRAY,
    tracker::Tracker,
};
use anyhow::{Result, ensure};
use windows_sys::Win32::{
    Foundation::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub struct Tray {
    data: NOTIFYICONDATAW,
    status: String,
    total: String,
    paused: bool,
    last: i64,
}

fn image(paused: bool) -> HICON {
    unsafe {
        LoadIconW(
            GetModuleHandleW(std::ptr::null()),
            if paused { 32513 } else { 32512 } as *const u16,
        )
    }
}

impl Tray {
    pub fn new(hwnd: HWND) -> Result<Self> {
        let data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_TIP | NIF_MESSAGE,
            uCallbackMessage: TRAY,
            hIcon: image(false),
            ..Default::default()
        };
        let mut tray = Self {
            data,
            status: String::new(),
            total: String::new(),
            paused: false,
            last: 0,
        };
        tray.add()?;
        Ok(tray)
    }

    pub fn add(&mut self) -> Result<()> {
        ensure!(
            unsafe { Shell_NotifyIconW(NIM_ADD, &self.data) } != 0,
            "Не удалось показать значок в трее"
        );
        Ok(())
    }

    pub fn remove(&self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.data);
        }
    }

    pub fn error(&mut self) {
        self.status = "Ошибка сохранения · откройте отчёт".into();
        self.update()
    }

    fn update(&mut self) {
        let tip = format!("WTF · {}\n{}\0", self.status, self.total);
        for (out, ch) in self.data.szTip.iter_mut().zip(tip.encode_utf16()) {
            *out = ch
        }
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &self.data);
        }
    }

    pub fn refresh(&mut self, tracker: &Tracker, force: bool) -> Result<()> {
        let t = now();
        let paused = tracker.db.paused > t;
        if !force && self.paused == paused && (0..30000).contains(&(t - self.last)) {
            return Ok(());
        }
        self.last = t;
        if self.paused != paused {
            self.data.hIcon = image(paused);
            self.paused = paused;
        }
        let (ms, good) = tracker.db.totals(midnight(0), t)?;
        let score = if ms == 0 {
            0
        } else {
            (good * 100 + ms / 2) / ms
        };
        self.total = format!(
            "Сегодня   {} ч {:02} мин   ·   {}%",
            ms / 3600000,
            ms / 60000 % 60,
            score
        );
        self.status = if paused {
            "Учёт приостановлен"
        } else if tracker.idle {
            "Простой"
        } else {
            "Идёт учёт времени"
        }
        .into();
        self.update();
        Ok(())
    }

    pub fn popup(&self) -> Result<Option<&'static str>> {
        let commands = [
            "", "open", "resume", "15", "30", "60", "tomorrow", "manual", "settings", "quit",
        ];
        unsafe {
            let menu = CreatePopupMenu();
            ensure!(!menu.is_null(), "Не удалось открыть меню");
            let item = |target: HMENU, flags: u32, id: usize, label: &str| {
                let text: Vec<u16> = label.encode_utf16().chain([0]).collect();
                AppendMenuW(target, flags, id, text.as_ptr());
            };
            item(menu, MF_GRAYED, 0, &self.status);
            item(menu, MF_GRAYED, 0, &self.total);
            item(menu, MF_SEPARATOR, 0, "");
            item(menu, MF_STRING, 1, "Открыть статистику");
            if self.paused {
                item(menu, MF_STRING, 2, "Возобновить");
            } else {
                let pause = CreatePopupMenu();
                for (id, label) in [
                    "На 15 минут",
                    "На 30 минут",
                    "На час",
                    "До завтра",
                    "До возобновления",
                ]
                .iter()
                .enumerate()
                {
                    item(pause, MF_STRING, id + 3, label);
                }
                item(menu, MF_POPUP, pause as usize, "Пауза");
            }
            item(menu, MF_STRING, 8, "Настройки");
            item(menu, MF_SEPARATOR, 0, "");
            item(menu, MF_STRING, 9, "Выход");
            let mut cursor = POINT::default();
            GetCursorPos(&mut cursor);
            SetForegroundWindow(self.data.hWnd);
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                cursor.x,
                cursor.y,
                0,
                self.data.hWnd,
                std::ptr::null(),
            );
            DestroyMenu(menu);
            PostMessageW(self.data.hWnd, WM_NULL, 0, 0);
            Ok(commands.get(id as usize).copied().filter(|s| !s.is_empty()))
        }
    }
}
