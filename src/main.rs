#![windows_subsystem = "windows"]
mod browser;
mod core;
mod desktop;
mod extension;
mod icons;
mod mcp;
mod platform;
mod report;
mod storage;
#[cfg(test)]
mod tests;
mod tracker;
mod tray;

use anyhow::{Result, ensure};
use core::{midnight, now};
use report::{Report, Update};
use std::{
    path::PathBuf,
    ptr::null_mut,
    time::{Duration, Instant},
};
use tao::{
    event::Event as TaoEvent,
    event_loop::{ControlFlow, EventLoopBuilder},
};
use tracker::Tracker;
use windows_sys::{
    Win32::{Foundation::*, System::Threading::CreateMutexW, UI::WindowsAndMessaging::*},
    core::w,
};

#[derive(Debug)]
enum Event {
    Focus,
    Checkpoint,
    Lock(bool),
    Sleep(bool),
    Open(bool),
    Popup,
    Recreate,
    Menu(String),
    Ipc(u32, String),
    ReportClosed(u32),
    Tab(isize, Option<String>),
    Address(isize, Option<String>),
}

fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--mcp") {
        let details = match (args.next().as_deref(), args.next()) {
            (None, None) => false,
            (Some("--details"), None) => true,
            _ => std::process::exit(2),
        };
        let _ = mcp::serve(details);
        return;
    }
    if std::env::args()
        .nth(1)
        .is_some_and(|s| s.starts_with("chrome-extension://"))
    {
        let _ = extension::host();
        return;
    }
    if let Err(e) = run() {
        let text: Vec<u16> = format!("{e:#}\0").encode_utf16().collect();
        unsafe {
            MessageBoxW(
                null_mut(),
                text.as_ptr(),
                w!("Where Time Flew"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}

fn run() -> Result<()> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("WTF");
    match std::env::args().nth(1).as_deref() {
        Some("--report-window") => return report::run(&dir, false),
        Some("--settings-window") => return report::run(&dir, true),
        _ => {}
    }
    unsafe {
        let mutex = CreateMutexW(null_mut(), 0, platform::RECEIVER);
        ensure!(!mutex.is_null(), "Не удалось создать мьютекс");
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let hwnd = FindWindowW(platform::RECEIVER, std::ptr::null());
            if !hwnd.is_null() && !std::env::args().any(|a| a == "--tray") {
                PostMessageW(hwnd, WM_APP, 0, 0);
            }
            return Ok(());
        }
    }
    std::fs::create_dir_all(&dir)?;
    let db = storage::Store::open(&dir.join("time.sqlite3"))?;
    let events = EventLoopBuilder::<Event>::with_user_event().build();
    let proxy = events.create_proxy();
    let hwnd = platform::listen(proxy.clone())?;
    let mut tray = tray::Tray::new(hwnd)?;
    let worker = proxy.clone();
    let browser = browser::worker(move |hwnd, site| {
        let _ = worker.send_event(Event::Address(hwnd, site));
    });
    let mut tracker = Tracker::new(db, browser);
    let mut report: Option<Report> = None;
    tracker.sample(true)?;
    tray.refresh(&tracker, true)?;
    if !std::env::args().any(|a| a == "--tray") {
        let _ = proxy.send_event(Event::Open(false));
    }
    let mut next = Instant::now() + Duration::from_secs(1);
    let mut error = None;
    events.run(move |event, _, flow| {
        if matches!(flow, ControlFlow::ExitWithCode(_)) {
            return;
        }
        let result = (|| -> Result<()> {
            let mut refresh = false;
            if let TaoEvent::UserEvent(event) = event {
                match event {
                    Event::ReportClosed(pid) => {
                        if report.as_ref().is_some_and(|r| r.pid == pid) {
                            report = None
                        }
                    }
                    Event::Recreate => tray.add()?,
                    Event::Popup => {
                        tracker.sample(false)?;
                        tracker.flush()?;
                        tray.refresh(&tracker, true)?;
                        if let Some(action) = tray.popup()? {
                            let _ = proxy.send_event(Event::Menu(action.into()));
                        }
                    }
                    Event::Open(settings) => {
                        if !report
                            .as_ref()
                            .is_some_and(|r| r.send(Update::Show(settings)).is_ok())
                        {
                            report = Some(Report::spawn(proxy.clone(), settings)?);
                        }
                        if let Some(reason) = error.take() {
                            report.as_ref().unwrap().notify(reason);
                        }
                    }
                    Event::Focus => tracker.sample(true)?,
                    Event::Checkpoint => {
                        tracker.sample(false)?;
                        tracker.flush()?;
                    }
                    Event::Lock(lock) => {
                        tracker.locked = lock;
                        tracker.sample(true)?
                    }
                    Event::Sleep(sleep) => {
                        tracker.sleeping = sleep;
                        tracker.sample(true)?
                    }
                    Event::Address(hwnd, site) => tracker.tab(hwnd, site, false)?,
                    Event::Tab(hwnd, site) => tracker.tab(hwnd, site, true)?,
                    Event::Menu(id) => {
                        match id.as_str() {
                            "quit" => {
                                tracker.sample(false)?;
                                tracker.stop()?;
                                report = None;
                                tray.remove();
                                *flow = ControlFlow::Exit;
                                return Ok(());
                            }
                            "open" | "settings" => {
                                let _ = proxy.send_event(Event::Open(id == "settings"));
                            }
                            _ => {
                                pause(&mut tracker, &id)?;
                                if let Some(window) = &report {
                                    window.send(Update::Refresh)?
                                }
                            }
                        }
                        refresh = true;
                    }
                    Event::Ipc(pid, message) => {
                        if let Some(window) = report.as_ref().filter(|w| w.pid == pid) {
                            refresh = window.handle(&message, &mut tracker, &dir)?;
                        }
                    }
                }
            }
            if Instant::now() >= next {
                next = Instant::now() + Duration::from_secs(1);
                tracker.sample(false)?;
            }
            if refresh {
                tracker.flush()?
            }
            tray.refresh(&tracker, refresh)?;
            Ok(())
        })();
        if let Err(e) = result {
            next = Instant::now() + Duration::from_secs(1);
            tray.error();
            if let Some(window) = &report {
                window.notify(e.to_string())
            } else {
                if error.is_none() {
                    let text: Vec<u16> = format!("{e:#}\0").encode_utf16().collect();
                    unsafe {
                        MessageBoxW(
                            null_mut(),
                            text.as_ptr(),
                            w!("Where Time Flew"),
                            MB_OK | MB_ICONERROR,
                        );
                    }
                }
                error = Some(e.to_string());
            }
        }
        if !matches!(flow, ControlFlow::ExitWithCode(_)) {
            *flow = ControlFlow::WaitUntil(next)
        }
    })
}

fn pause(tracker: &mut Tracker, action: &str) -> Result<()> {
    let until = match action {
        "tomorrow" => midnight(1),
        "manual" => 253402300799000,
        "resume" => 0,
        "15" | "30" | "60" => now() + action.parse::<i64>()? * 60000,
        _ => anyhow::bail!("Неизвестный срок паузы"),
    };
    tracker.sample(false)?;
    tracker.db.pause(until)?;
    tracker.sample(true)
}
