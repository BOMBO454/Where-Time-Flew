use crate::core::domain;
use std::sync::mpsc::{self, SyncSender};
use windows::{
    Win32::{
        Foundation::HWND,
        System::{Com::*, Variant::VARIANT},
        UI::Accessibility::*,
    },
    core::*,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Browser {
    Chrome,
    Yandex,
}

impl Browser {
    pub fn from_key(key: Option<&str>) -> Option<Self> {
        match key {
            Some("app:chrome.exe") => Some(Self::Chrome),
            Some("app:browser.exe") => Some(Self::Yandex),
            _ => None,
        }
    }
}

pub type Request = Option<(isize, Browser)>;

pub fn worker(report: impl Fn(isize, Option<String>) + Send + 'static) -> SyncSender<Request> {
    let (send, recv) = mpsc::sync_channel(0);
    std::thread::spawn(move || unsafe {
        let mut automation = None;
        let mut cached = None;
        while let Ok(request) = recv.recv() {
            let Some((hwnd, kind)) = request else {
                cached = None;
                continue;
            };
            if automation.is_none() {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    return;
                }
                let Ok(client) = CoCreateInstance::<_, IUIAutomation>(
                    &CUIAutomation,
                    None,
                    CLSCTX_INPROC_SERVER,
                ) else {
                    return;
                };
                automation = Some(client);
            }
            let result = read(automation.as_ref().unwrap(), hwnd, kind, &mut cached);
            if result.is_err() {
                cached = None
            }
            report(hwnd, result.ok().flatten());
        }
        drop(cached);
        if automation.is_some() {
            drop(automation);
            CoUninitialize()
        }
    });
    send
}

struct Controls {
    hwnd: isize,
    address: IUIAutomationElement,
    profile: IUIAutomationElement,
}

unsafe fn read(
    automation: &IUIAutomation,
    hwnd: isize,
    kind: Browser,
    cache: &mut Option<Controls>,
) -> Result<Option<String>> {
    unsafe {
        if cache.as_ref().is_none_or(|c| c.hwnd != hwnd) {
            let root = automation.ElementFromHandle(HWND(hwnd as _))?;
            let find = |element: &IUIAutomationElement, class: &str| {
                let cond = automation
                    .CreatePropertyCondition(UIA_ClassNamePropertyId, &VARIANT::from(class))?;
                element.FindFirst(TreeScope_Descendants, &cond)
            };
            let (toolbar, address, profile) = match kind {
                Browser::Chrome => (
                    find(&root, "ToolbarView")?,
                    "OmniboxViewViews",
                    "AvatarToolbarButton",
                ),
                Browser::Yandex => (root, "SmartboxEditField", "CustoAvatarIconView"),
            };
            *cache = Some(Controls {
                hwnd,
                profile: find(&toolbar, profile)?,
                address: find(&toolbar, address)?,
            });
        }
        let controls = cache.as_ref().unwrap();
        let profile = controls.profile.CurrentName()?.to_string().to_lowercase();
        let label = controls.address.CurrentName()?.to_string().to_lowercase();
        let supported =
            label.starts_with("адресная строка") || label.starts_with("address and search bar");
        if !supported
            || profile.is_empty()
            || ["инкогнито", "incognito", "guest", "гость"]
                .iter()
                .any(|s| profile.contains(s))
            || controls.address.CurrentHasKeyboardFocus()?.as_bool()
            || controls.address.CurrentIsOffscreen()?.as_bool()
        {
            return Ok(None);
        }
        let value: IUIAutomationValuePattern =
            controls.address.GetCurrentPatternAs(UIA_ValuePatternId)?;
        Ok(domain(&value.CurrentValue()?.to_string()))
    }
}
