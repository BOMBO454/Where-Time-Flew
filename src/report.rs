//! The WebView and its DLLs live only while a report window is open.
//! The parent owns SQLite. Pipes are private to the spawned process pair.
use crate::Event;
use anyhow::{Context, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    io::{self, BufRead, Write},
    path::Path,
    process::{Command, Stdio},
    sync::mpsc::{self, SyncSender},
    thread,
};
use tao::{
    dpi::{LogicalSize, PhysicalSize},
    event::{Event as WindowEventLoop, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::{IconExtWindows, WindowBuilderExtWindows},
    window::{Icon, WindowBuilder},
};
use wry::{WebContext, WebViewBuilder};

#[derive(Serialize, Deserialize, Debug)]
pub enum Update {
    Icons(std::collections::HashMap<String, String>),
    State(Value),
    Notice(String),
    Show(bool),
    Refresh,
    Shutdown,
}

pub struct Report {
    pub pid: u32,
    send: SyncSender<Update>,
}

impl Report {
    pub fn spawn(proxy: EventLoopProxy<Event>, settings: bool) -> Result<Self> {
        let mut child = Command::new(std::env::current_exe()?)
            .arg(if settings {
                "--settings-window"
            } else {
                "--report-window"
            })
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let pid = child.id();
        let mut input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let (send, recv) = mpsc::sync_channel(8);
        thread::spawn(move || {
            for update in recv {
                let Ok(bytes) = serde_json::to_vec(&update) else {
                    break;
                };
                if input
                    .write_all(&bytes)
                    .and_then(|_| input.write_all(b"\n"))
                    .is_err()
                {
                    break;
                }
            }
        });
        thread::spawn(move || {
            for line in io::BufReader::new(output).lines().map_while(Result::ok) {
                if proxy.send_event(Event::Ipc(pid, line)).is_err() {
                    break;
                }
            }
            let _ = child.wait();
            let _ = proxy.send_event(Event::ReportClosed(pid));
        });
        Ok(Self { pid, send })
    }

    pub fn send(&self, update: Update) -> Result<()> {
        self.send
            .try_send(update)
            .context("Окно статистики недоступно")
    }
    pub fn notify(&self, text: String) {
        let _ = self.send(Update::Notice(text));
    }
}

pub fn run(dir: &Path, settings: bool) -> Result<()> {
    let events = EventLoopBuilder::<Update>::with_user_event().build();
    let proxy = events.create_proxy();
    let icons = crate::icons::worker(dir, proxy.clone());
    let window = WindowBuilder::new()
        .with_window_icon(Icon::from_resource(32512, Some(PhysicalSize::new(32, 32))).ok())
        .with_taskbar_icon(Icon::from_resource(32512, Some(PhysicalSize::new(64, 64))).ok())
        .with_title("WTF  ·  Where Time Flew")
        .with_inner_size(LogicalSize::new(920., 760.))
        .with_min_inner_size(LogicalSize::new(610., 490.))
        .with_visible(false)
        .build(&events)?;
    let mut context = WebContext::new(Some(dir.join("WebView")));
    let html = include_str!("../ui/index.html")
        .replace("/*STYLE*/", include_str!("../ui/style.css"))
        .replace(
            "/*MARK*/",
            &STANDARD.encode(include_bytes!("../site/mark.svg")),
        )
        .replace("/*CODE*/", include_str!("../ui/dist/app.js"));
    let web = WebViewBuilder::new_with_web_context(&mut context)
        .with_initialization_script(format!("window.startSettings={settings}"))
        .with_html(html)
        .with_navigation_handler(|s| s == "about:blank" || s.starts_with("data:text/html"))
        .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            if let Some(keys) = req.body().strip_prefix("icons:") {
                if let Ok(batch) = serde_json::from_str::<Vec<String>>(keys) {
                    let _ = icons.send(batch);
                }
                return;
            }
            let _ = writeln!(io::stdout().lock(), "{}", req.body());
        })
        .build(&window)?;
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            let Ok(update) = serde_json::from_str(&line) else {
                break;
            };
            if proxy.send_event(update).is_err() {
                break;
            }
        }
        let _ = proxy.send_event(Update::Shutdown);
    });
    window.set_visible(true);
    window.set_focus();
    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            WindowEventLoop::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            }
            | WindowEventLoop::UserEvent(Update::Shutdown) => *flow = ControlFlow::Exit,
            WindowEventLoop::UserEvent(Update::Show(settings)) => {
                window.set_minimized(false);
                window.set_focus();
                if settings {
                    let _ = web.evaluate_script("navigate('settings')");
                }
            }
            WindowEventLoop::UserEvent(Update::Notice(message)) => {
                let _ = web.evaluate_script(&format!("notify({})", serde_json::json!(message)));
            }
            WindowEventLoop::UserEvent(Update::Refresh) => {
                let _ = web.evaluate_script("refresh()");
            }
            WindowEventLoop::UserEvent(Update::State(data)) => {
                let _ = web.evaluate_script(&format!("receive({data})"));
            }
            WindowEventLoop::UserEvent(Update::Icons(data)) => {
                let _ = web.evaluate_script(&format!("receiveIcons({})", serde_json::json!(data)));
            }
            _ => {}
        }
    })
}
