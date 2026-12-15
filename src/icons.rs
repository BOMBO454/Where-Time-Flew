//! Resolve icons off the UI thread, only while the report is open.
use crate::{platform, report::Update};
use base64::{Engine, engine::general_purpose::STANDARD};
use rusqlite::{Connection, OpenFlags};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::mpsc,
};
use tao::event_loop::EventLoopProxy;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Shell::ExtractIconExW, WindowsAndMessaging::*},
};
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
};

pub fn worker(dir: &Path, proxy: EventLoopProxy<Update>) -> mpsc::Sender<Vec<String>> {
    let (send, recv) = mpsc::channel::<Vec<String>>();
    let database = dir.join("time.sqlite3");
    std::thread::spawn(move || {
        let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY).ok();
        let mut running = HashMap::<String, String>::new();
        unsafe {
            EnumWindows(Some(collect_window), &mut running as *mut _ as isize);
        }
        let profiles = profiles();
        for keys in recv {
            let mut found = HashMap::new();
            for key in keys {
                let bytes = if let Some(site) = key.strip_prefix("site:") {
                    profiles.iter().find_map(|path| favicon(path, site))
                } else if let Some(exe) = key.strip_prefix("app:") {
                    let saved = db.as_ref().and_then(|db| {
                        db.query_row("SELECT path FROM apps WHERE source=?", [&key], |r| {
                            r.get::<_, String>(0)
                        })
                        .ok()
                    });
                    running
                        .get(&key)
                        .cloned()
                        .or(saved)
                        .or_else(|| registered(exe))
                        .and_then(|path| app_icon(Path::new(&path)))
                } else {
                    None
                };
                if let Some(bytes) = bytes {
                    found.insert(key, STANDARD.encode(bytes));
                }
            }
            if !found.is_empty() && proxy.send_event(Update::Icons(found)).is_err() {
                break;
            }
        }
    });
    send
}

unsafe extern "system" fn collect_window(hwnd: HWND, param: LPARAM) -> i32 {
    if unsafe { IsWindowVisible(hwnd) } != 0
        && let Some((key, path)) = platform::application(hwnd as isize)
    {
        let map = unsafe { &mut *(param as *mut HashMap<String, String>) };
        map.insert(key, path);
    }
    1
}

fn registered(exe: &str) -> Option<String> {
    if exe.contains(['\\', '/', ':']) || !exe.ends_with(".exe") {
        return None;
    }
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{exe}");
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .find_map(|root| {
            RegKey::predef(root)
                .open_subkey(&key)
                .ok()?
                .get_value::<String, _>("")
                .ok()
                .map(|p| p.trim_matches('"').to_owned())
        })
}

fn profiles() -> Vec<PathBuf> {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return vec![];
    };
    [
        r"Yandex\YandexBrowser\User Data",
        r"Google\Chrome\User Data",
    ]
    .into_iter()
    .filter_map(|dir| std::fs::read_dir(Path::new(&local).join(dir)).ok())
    .flatten()
    .flatten()
    .filter(|entry| {
        let name = entry.file_name();
        name == "Default" || name.to_string_lossy().starts_with("Profile ")
    })
    .map(|e| e.path().join("Favicons"))
    .filter(|p| p.is_file())
    .collect()
}

fn favicon(path: &Path, site: &str) -> Option<Vec<u8>> {
    // Open a short-lived, read-only view. A browser cache update can invalidate it.
    let mut uri = url::Url::from_file_path(path).ok()?;
    uri.set_query(Some("mode=ro&immutable=1"));
    let db = Connection::open_with_flags(
        uri.as_str(),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI,
    )
    .ok()?;
    for prefix in ["https://", "https://www.", "http://", "http://www."] {
        let start = format!("{prefix}{site}/");
        let end = format!("{prefix}{site}0");
        let bytes=db.query_row("SELECT image_data FROM favicon_bitmaps
            WHERE icon_id=(SELECT icon_id FROM icon_mapping WHERE page_url>=? AND page_url<? LIMIT 1)
            AND length(image_data) BETWEEN 8 AND 65536 AND width BETWEEN 1 AND 256
            ORDER BY abs(width-32) LIMIT 1",[start,end],|r|r.get::<_,Vec<u8>>(0));
        if let Ok(bytes) = bytes
            && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
        {
            return Some(bytes);
        }
    }
    None
}

fn app_icon(path: &Path) -> Option<Vec<u8>> {
    if !path.is_absolute() || path.to_string_lossy().starts_with(r"\\") || !path.is_file() {
        return None;
    }
    let wide: Vec<_> = path.to_string_lossy().encode_utf16().chain([0]).collect();
    let mut icon = null_mut();
    let pixels = unsafe {
        ExtractIconExW(wide.as_ptr(), 0, &mut icon, null_mut(), 1);
        if icon.is_null() {
            return None;
        }
        let result = draw(icon);
        DestroyIcon(icon);
        result?
    };
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, 32, 32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .ok()?
        .write_image_data(&pixels)
        .ok()?;
    Some(bytes)
}

unsafe fn draw(icon: HICON) -> Option<Vec<u8>> {
    unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: 32,
                biHeight: -32,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut ptr = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        if bitmap.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bitmap);
        let ok = DrawIconEx(dc, 0, 0, icon, 32, 32, 0, null_mut(), DI_NORMAL);
        GdiFlush();
        let mut pixels = std::slice::from_raw_parts(ptr.cast::<u8>(), 32 * 32 * 4).to_vec();
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        let (rgba, _) = pixels.as_chunks_mut::<4>();
        if ok == 0 || rgba.iter().all(|p| p[3] == 0) {
            return None;
        }
        for pixel in rgba {
            pixel.swap(0, 2);
            let alpha = pixel[3] as u16;
            if alpha > 0 && alpha < 255 {
                for channel in &mut pixel[..3] {
                    *channel = (*channel as u16 * 255 / alpha).min(255) as u8;
                }
            }
        }
        Some(pixels)
    }
}
