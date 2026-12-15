use crate::{Event, core::domain};
use anyhow::{Result, ensure};
use std::{path::Path, ptr::null_mut, sync::OnceLock};
use tao::event_loop::EventLoopProxy;
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{
            DataExchange::COPYDATASTRUCT, RemoteDesktop::*, SystemInformation::GetTickCount,
            Threading::*,
        },
        UI::{Accessibility::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
    core::w,
};
use winreg::{RegKey, enums::*};

static SENDER: OnceLock<EventLoopProxy<Event>> = OnceLock::new();
static TASKBAR: OnceLock<u32> = OnceLock::new();
pub const TRAY: u32 = WM_APP + 1;
pub const RECEIVER: *const u16 = w!("WhereTimeFlew.Collector");
pub const BROWSER: usize = 0x575446;

fn post(event: Event) {
    if let Some(proxy) = SENDER.get() {
        let _ = proxy.send_event(event);
    }
}

unsafe extern "system" fn focus(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    post(Event::Focus);
}

unsafe extern "system" fn messages(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        TRAY => match lp as u32 {
            WM_LBUTTONUP => post(Event::Open(false)),
            WM_RBUTTONUP => post(Event::Popup),
            _ => {}
        },
        id if Some(&id) == TASKBAR.get() => post(Event::Recreate),
        WM_WTSSESSION_CHANGE => match wp {
            7 | 2 | 4 => post(Event::Lock(true)),
            8 | 1 | 3 => post(Event::Lock(false)),
            _ => {}
        },
        WM_POWERBROADCAST => match wp as u32 {
            PBT_APMSUSPEND => post(Event::Sleep(true)),
            PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => post(Event::Sleep(false)),
            _ => {}
        },
        WM_COPYDATA if lp != 0 => unsafe {
            let data = &*(lp as *const COPYDATASTRUCT);
            if data.dwData == BROWSER && data.cbData <= 255 && !data.lpData.is_null() {
                let bytes =
                    std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize);
                let site = std::str::from_utf8(bytes).ok().and_then(domain);
                post(Event::Tab(GetForegroundWindow() as isize, site));
                return 1;
            }
        },
        WM_APP => post(Event::Open(false)),
        WM_CLOSE => {
            post(Event::Menu("quit".into()));
            return 0;
        }
        WM_QUERYENDSESSION => {
            post(Event::Checkpoint);
            return 1;
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

pub fn listen(proxy: EventLoopProxy<Event>) -> Result<HWND> {
    SENDER.set(proxy).ok();
    unsafe {
        let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null());
        TASKBAR
            .set(RegisterWindowMessageW(w!("TaskbarCreated")))
            .ok();
        let class = WNDCLASSW {
            lpfnWndProc: Some(messages),
            hInstance: module,
            lpszClassName: RECEIVER,
            ..Default::default()
        };
        ensure!(
            RegisterClassW(&class) != 0,
            "Не удалось создать приёмник событий"
        );
        let hwnd = CreateWindowExW(
            0,
            RECEIVER,
            RECEIVER,
            0,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null_mut(),
        );
        ensure!(!hwnd.is_null(), "Не удалось создать служебное окно");
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        ensure!(
            !SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                null_mut(),
                Some(focus),
                0,
                0,
                WINEVENT_OUTOFCONTEXT
            )
            .is_null(),
            "Не удалось подключить события Windows"
        );
        Ok(hwnd)
    }
}

pub fn idle_ms() -> i64 {
    let mut info = LASTINPUTINFO {
        cbSize: size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    unsafe {
        if GetLastInputInfo(&mut info) == 0 {
            0
        } else {
            GetTickCount().wrapping_sub(info.dwTime) as i64
        }
    }
}

pub fn application(hwnd: isize) -> Option<(String, String)> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd as _, &mut pid);
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return None;
        }
        let mut path = [0u16; 2048];
        let mut len = path.len() as u32;
        let ok = QueryFullProcessImageNameW(handle, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(handle);
        if ok == 0 {
            return None;
        }
        let full_path = String::from_utf16_lossy(&path[..len as usize]);
        if std::env::current_exe()
            .is_ok_and(|exe| exe.to_string_lossy().eq_ignore_ascii_case(&full_path))
        {
            return None;
        }
        let name = Path::new(&full_path)
            .file_name()?
            .to_string_lossy()
            .to_lowercase();
        if matches!(
            name.as_str(),
            "lockapp.exe" | "logonui.exe" | "screensaver.scr" | "shellexperiencehost.exe"
        ) {
            return None;
        }
        Some((format!("app:{name}"), full_path))
    }
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub fn autostart() -> bool {
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(RUN)
        .and_then(|k| k.get_value::<String, _>("WhereTimeFlew"))
        .is_ok()
}
pub fn set_autostart(enable: bool) -> Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN)?;
    if enable {
        key.set_value(
            "WhereTimeFlew",
            &format!("\"{}\" --tray", std::env::current_exe()?.display()),
        )?;
    } else if autostart() {
        key.delete_value("WhereTimeFlew")?
    }
    Ok(())
}
