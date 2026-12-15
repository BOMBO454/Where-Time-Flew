use crate::{
    browser::{Browser, Request},
    core::{Session, now},
    platform,
    storage::Store,
};
use anyhow::Result;
use std::sync::mpsc::SyncSender;
use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

pub struct Tracker {
    pub db: Store,
    pub locked: bool,
    pub sleeping: bool,
    connected_until: i64,
    pub idle: bool,
    pub current: Option<Session>,
    hwnd: isize,
    app: Option<String>,
    site: Option<String>,
    last: i64,
    saved: i64,
    active_since: i64,
    browser: SyncSender<Request>,
    request: i64,
    confirmed: i64,
}

impl Tracker {
    pub fn new(db: Store, browser: SyncSender<Request>) -> Self {
        Self {
            db,
            locked: false,
            sleeping: false,
            connected_until: 0,
            idle: false,
            current: None,
            hwnd: 0,
            app: None,
            site: None,
            last: now(),
            saved: 0,
            active_since: now(),
            browser,
            request: 0,
            confirmed: 0,
        }
    }

    pub fn stop(&mut self) -> Result<()> {
        if let Some(s) = &self.current {
            self.db.save(s)?
        }
        self.current = None;
        Ok(())
    }

    pub fn flush(&mut self) -> Result<()> {
        if let Some(s) = &self.current {
            self.db.save(s)?
        }
        self.saved = self.last;
        Ok(())
    }

    pub fn tab(&mut self, hwnd: isize, site: Option<String>, extension: bool) -> Result<()> {
        let t = now();
        let Some(kind) = Browser::from_key(self.app.as_deref()) else {
            return Ok(());
        };
        if !self.db.settings.sites
            || self
                .app
                .as_ref()
                .is_some_and(|k| self.db.settings.excluded(k))
            || hwnd != self.hwnd
            || hwnd != unsafe { GetForegroundWindow() } as isize
            || (extension && kind != Browser::Chrome)
        {
            return Ok(());
        }
        if extension {
            self.connected_until = t + 6500;
        } else if t < self.connected_until || t - self.request > 1900 {
            return Ok(());
        }
        self.confirmed = t;
        self.site = site.map(|s| format!("site:{s}"));
        self.sample(false)
    }

    pub fn sample(&mut self, force: bool) -> Result<()> {
        let t = now();
        let gap = t - self.last;
        if !(0..=10000).contains(&gap) {
            self.stop()?;
            self.reset(t);
        }
        self.last = t;
        if let Some(s) = &mut self.current {
            s.end = t
        }
        if self.db.paused > t || self.locked || self.sleeping {
            self.stop()?;
            self.reset(t);
            return Ok(());
        }
        if self.db.paused != 0 {
            self.db.pause(0)?
        }
        let hwnd = unsafe { GetForegroundWindow() } as isize;
        if hwnd != self.hwnd || force {
            if hwnd != self.hwnd {
                self.site = None;
                self.request = 0;
                self.connected_until = 0;
                if Browser::from_key(self.app.as_deref()).is_some() {
                    let _ = self.browser.try_send(None);
                }
            }
            self.hwnd = hwnd;
            self.app = platform::application(hwnd).map(|(key, path)| {
                if !self.db.settings.excluded(&key) {
                    self.db.remember_app(&key, &path);
                }
                key
            });
        }

        let idle_ms = platform::idle_ms();
        let idle = idle_ms >= self.db.settings.idle * 60_000;
        if idle != self.idle {
            if idle {
                self.stop()?;
                self.db.mark_idle((t - idle_ms).max(self.active_since))?;
            } else {
                if let Some(s) = &mut self.current {
                    s.end = (t - idle_ms).max(s.start)
                }
                self.stop()?;
                self.active_since = t;
                self.site = None;
                self.request = 0;
            }
            self.idle = idle;
        }

        let mut key = self.app.clone().filter(|k| !self.db.settings.excluded(k));
        if let Some(kind) = Browser::from_key(key.as_deref()).filter(|_| self.db.settings.sites) {
            if !idle
                && t >= self.connected_until
                && t - self.request >= 900
                && self.browser.try_send(Some((hwnd, kind))).is_ok()
            {
                self.request = t
            }
            if !idle && t - self.confirmed > 6500 {
                self.site = None
            }
            if let Some(site) = &self.site {
                key = (!self.db.settings.excluded(site)).then(|| site.clone());
            }
        } else if self.site.is_some() {
            self.site = None;
            self.request = 0;
            self.connected_until = 0;
            let _ = self.browser.try_send(None);
        }
        if self.current.as_ref().map(|s| s.key.as_str()) != key.as_deref() {
            self.stop()?;
            self.current = key.map(|k| Session::new(k, t, idle));
            self.saved = t;
        }
        if t - self.saved >= 30000 {
            self.flush()?
        }
        Ok(())
    }

    fn reset(&mut self, t: i64) {
        if self.hwnd != 0 {
            let _ = self.browser.try_send(None);
        }
        self.hwnd = 0;
        self.app = None;
        self.site = None;
        self.idle = false;
        self.active_since = t;
        self.connected_until = 0;
    }
}
