use crate::{
    platform,
    report::{Report, Update},
    tracker::Tracker,
};
use anyhow::{Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{io::Write, path::Path};

#[derive(Deserialize)]
struct Message {
    action: String,
    from: i64,
    to: i64,
    #[serde(default)]
    categories: bool,
    #[serde(default)]
    data: Value,
}

impl Report {
    pub fn handle(&self, message: &str, tracker: &mut Tracker, dir: &Path) -> Result<bool> {
        let Message {
            action,
            from,
            to,
            data,
            categories,
        } = serde_json::from_str(message)?;
        ensure!(
            to > from && to.saturating_sub(from) <= 32 * 86400000,
            "Некорректный диапазон"
        );
        tracker.sample(false)?;
        tracker.flush()?;
        let text = || data.as_str().unwrap_or_default();
        match action.as_str() {
            "read" => {}
            "settings" => {
                tracker
                    .db
                    .configure(serde_json::from_value(data.clone())?)?;
                tracker.sample(true)?;
            }
            "pause" => crate::pause(tracker, text())?,
            "autostart" => platform::set_autostart(data == true)?,
            "clear" => {
                ensure!(text() == "clear", "Подтвердите удаление");
                tracker.stop()?;
                tracker.db.clear()?;
                tracker.sample(true)?;
            }
            "change" => {
                let id = data["id"].as_str().unwrap_or_default();
                if tracker.current.as_ref().is_some_and(|s| s.id == id) {
                    tracker.stop()?
                }
                tracker.db.change(id, data["key"].as_str(), from, to)?;
                tracker.sample(true)?;
            }
            "export" => self.notify(export(dir, tracker, from, to)?),
            "extension" => crate::extension::install(dir)?,
            _ => anyhow::bail!("Неизвестная команда"),
        }
        let state = json!({
            "settings": tracker.db.settings,
            "sessions": tracker.db.sessions(from,to)?,
            "sources": if categories {tracker.db.sources()?} else {vec![]},
            "paused": tracker.db.paused,
            "idle": tracker.idle,
            "autostart": platform::autostart(),
            "executable": std::env::current_exe()?,
            "from": from,
            "to": to
        });
        self.send(Update::State(state))?;
        Ok(action != "read")
    }
}

fn export(dir: &Path, tracker: &Tracker, from: i64, to: i64) -> Result<String> {
    let path = dir.join(format!(
        "WTF-{}.csv",
        chrono::Local::now().format("%Y-%m-%d_%H-%M-%S-%3f")
    ));
    let mut file = std::fs::File::create_new(&path)?;
    writeln!(
        file,
        "\u{feff}Начало UTC;Конец UTC;Источник;Категория;Секунды;Простой"
    )?;
    let date = |t| {
        chrono::DateTime::from_timestamp_millis(t)
            .unwrap()
            .to_rfc3339()
    };
    let escape = |s: &str| {
        let guard = if s.trim_start().starts_with(['=', '+', '-', '@']) {
            "'"
        } else {
            ""
        };
        format!("\"{guard}{}\"", s.replace('"', "\"\""))
    };
    for row in tracker.db.sessions(from, to)? {
        let settings = &tracker.db.settings;
        let name = settings
            .rule(&row.key)
            .and_then(|r| settings.categories.iter().find(|c| c.id == r.category))
            .map(|c| c.name.as_str())
            .unwrap_or("Без категории");
        writeln!(
            file,
            "{};{};{};{};{};{}",
            date(row.start),
            date(row.end),
            escape(&row.key),
            escape(name),
            (row.end - row.start) as f64 / 1000.,
            row.idle
        )?;
    }
    file.flush()?;
    std::process::Command::new("explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .spawn()?;
    Ok(format!("CSV сохранён в {}", path.display()))
}
