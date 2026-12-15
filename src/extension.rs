use crate::{
    core::domain,
    platform::{BROWSER, RECEIVER},
};
use anyhow::{Result, ensure};
use serde_json::json;
use std::{fs, io::Read, path::Path};
use windows_sys::Win32::{System::DataExchange::COPYDATASTRUCT, UI::WindowsAndMessaging::*};
use winreg::{RegKey, enums::HKEY_CURRENT_USER};

const ORIGIN: &str = "chrome-extension://jddmcfkdpedhhneknnmfioapikhekfid/";

pub fn host() -> Result<()> {
    ensure!(
        std::env::args().nth(1).as_deref() == Some(ORIGIN),
        "Unknown origin"
    );
    let mut input = std::io::stdin().lock();
    let mut size = [0; 4];
    while input.read_exact(&mut size).is_ok() {
        let len = u32::from_le_bytes(size) as usize;
        ensure!(len < 2048, "Invalid message");
        let mut bytes = vec![0; len];
        input.read_exact(&mut bytes)?;
        let message: serde_json::Value = serde_json::from_slice(&bytes)?;
        let host = message["domain"]
            .as_str()
            .and_then(domain)
            .unwrap_or_default();
        let packet = COPYDATASTRUCT {
            dwData: BROWSER,
            cbData: host.len() as u32,
            lpData: host.as_ptr() as _,
        };
        unsafe {
            let window = FindWindowW(RECEIVER, std::ptr::null());
            if !window.is_null() {
                SendMessageTimeoutW(
                    window,
                    WM_COPYDATA,
                    0,
                    &packet as *const _ as isize,
                    SMTO_ABORTIFHUNG,
                    500,
                    std::ptr::null_mut(),
                );
            }
        }
    }
    Ok(())
}

pub fn install(dir: &Path) -> Result<()> {
    let extension = dir.join("Chrome");
    fs::create_dir_all(&extension)?;
    fs::write(
        extension.join("manifest.json"),
        include_bytes!("../extension/manifest.json"),
    )?;
    fs::write(
        extension.join("worker.js"),
        include_bytes!("../extension/worker.js"),
    )?;
    let path = dir.join("native-host.json");
    fs::write(
        &path,
        serde_json::to_vec_pretty(&json!({
            "name":"local.wtf.time","type":"stdio","description":"Where Time Flew",
            "path":std::env::current_exe()?,"allowed_origins":[ORIGIN]
        }))?,
    )?;
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
        .create_subkey(r"Software\Google\Chrome\NativeMessagingHosts\local.wtf.time")?;
    key.set_value("", &path.to_string_lossy().to_string())?;
    std::process::Command::new("explorer.exe")
        .arg(extension)
        .spawn()?;
    Ok(())
}
