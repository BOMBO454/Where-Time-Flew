use chrono::{Local, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub fn now() -> i64 {
    Utc::now().timestamp_millis()
}

pub fn midnight(offset: u64) -> i64 {
    let date = Local::now().date_naive() + chrono::Days::new(offset);
    date.and_hms_opt(0, 0, 0)
        .unwrap()
        .and_local_timezone(Local)
        .earliest()
        .map(|t| t.timestamp_millis())
        .unwrap_or_else(now)
}

// A domain is the only web identifier allowed beyond the browser adapter.
pub fn domain(text: &str) -> Option<String> {
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return None;
    }
    let url = if text.contains("://") {
        url::Url::parse(text)
    } else {
        url::Url::parse(&format!("https://{text}"))
    }
    .ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let host = url
        .host_str()?
        .trim_end_matches('.')
        .trim_start_matches("www.");
    (host.contains('.') || host == "localhost" || host.starts_with('[')).then(|| host.to_owned())
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    pub color: String,
    pub score: i8,
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub category: String,
    pub score: Option<i8>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub categories: Vec<Category>,
    pub rules: BTreeMap<String, Rule>,
    pub excluded: BTreeSet<String>,
    pub idle: i64,
    pub theme: String,
    pub sites: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let mut categories = Vec::new();
        let mut rules = BTreeMap::new();
        for (id, name, color, score, items) in [
            (
                "dev",
                "Разработка",
                "#5d79d6",
                1,
                "code.exe cursor.exe devenv.exe idea64.exe pycharm64.exe rustrover64.exe codex.exe windowsterminal.exe github.com gitlab.com stackoverflow.com docs.rs localhost",
            ),
            (
                "work",
                "Работа",
                "#389981",
                1,
                "winword.exe excel.exe powerpnt.exe notion.exe notion.so chatgpt.com docs.google.com linear.app",
            ),
            (
                "study",
                "Обучение",
                "#ae8ad7",
                1,
                "wikipedia.org habr.com coursera.org stepik.org",
            ),
            (
                "design",
                "Дизайн",
                "#cb7398",
                1,
                "figma.exe photoshop.exe illustrator.exe figma.com blender.exe",
            ),
            (
                "chat",
                "Общение",
                "#d8a044",
                0,
                "telegram.exe whatsapp.exe slack.exe discord.exe teams.exe ms-teams.exe zoom.exe web.telegram.org mail.google.com",
            ),
            (
                "system",
                "Система",
                "#929eaf",
                0,
                "explorer.exe taskmgr.exe systemsettings.exe",
            ),
            (
                "social",
                "Соцсети",
                "#d47463",
                -1,
                "vk.com x.com reddit.com instagram.com facebook.com",
            ),
            (
                "fun",
                "Развлечения",
                "#df895c",
                -1,
                "youtube.com youtu.be twitch.tv netflix.com tiktok.com",
            ),
            (
                "games",
                "Игры",
                "#9385d9",
                -1,
                "steam.exe epicgameslauncher.exe riotclientservices.exe",
            ),
        ] {
            categories.push(Category {
                id: id.into(),
                name: name.into(),
                color: color.into(),
                score,
            });
            for item in items.split_whitespace() {
                let kind = if item.ends_with(".exe") {
                    "app"
                } else {
                    "site"
                };
                rules.insert(
                    format!("{kind}:{item}"),
                    Rule {
                        category: id.into(),
                        score: None,
                    },
                );
            }
        }
        Self {
            categories,
            rules,
            excluded: BTreeSet::new(),
            idle: 5,
            theme: "auto".into(),
            sites: true,
        }
    }
}

impl Settings {
    pub fn valid(&self) -> bool {
        (1..=120).contains(&self.idle)
            && self.categories.iter().all(|c| {
                !c.name.trim().is_empty()
                    && c.name.len() <= 200
                    && (-1..=1).contains(&c.score)
                    && c.color.len() == 7
                    && c.color.starts_with('#')
                    && c.color[1..].bytes().all(|b| b.is_ascii_hexdigit())
            })
            && self
                .rules
                .values()
                .all(|r| r.score.is_none_or(|s| (-1..=1).contains(&s)))
    }

    pub fn rule(&self, key: &str) -> Option<&Rule> {
        self.rules.get(key).or_else(|| {
            let mut host = key.strip_prefix("site:")?;
            while let Some((_, tail)) = host.split_once('.') {
                if let Some(rule) = self.rules.get(&format!("site:{tail}")) {
                    return Some(rule);
                }
                host = tail;
            }
            None
        })
    }

    pub fn excluded(&self, key: &str) -> bool {
        self.excluded.contains(key)
            || key.strip_prefix("site:").is_some_and(|host| {
                self.excluded
                    .iter()
                    .filter_map(|s| s.strip_prefix("site:"))
                    .any(|base| host.ends_with(&format!(".{base}")))
            })
    }

    pub fn productive(&self, key: &str) -> bool {
        self.classify(key).1 == 1
    }

    pub fn classify(&self, key: &str) -> (Option<&Category>, i8) {
        let rule = self.rule(key);
        let category = rule.and_then(|r| self.categories.iter().find(|c| c.id == r.category));
        let score = rule
            .and_then(|r| r.score)
            .or_else(|| category.map(|c| c.score))
            .unwrap_or(0);
        (category, score)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Session {
    pub id: String,
    pub key: String,
    pub start: i64,
    pub end: i64,
    pub idle: bool,
}

impl Session {
    pub fn new(key: String, start: i64, idle: bool) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            key,
            start,
            end: start,
            idle,
        }
    }
}
