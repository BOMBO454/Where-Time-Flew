use crate::{
    core::{Session, Settings, domain},
    storage::Store,
};
use std::path::Path;

#[test]
#[ignore = "Needs a Windows test profile open on example.org"]
fn browser_test_window() {
    let handle = std::env::var("WTF_TEST_HWND")
        .unwrap()
        .parse::<isize>()
        .unwrap();
    let (key, _) = crate::platform::application(handle).unwrap();
    let kind = crate::browser::Browser::from_key(Some(&key)).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = crate::browser::worker(move |_, site| tx.send(site).unwrap());
    worker.send(Some((handle, kind))).unwrap();
    let domain = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
    let expected = std::env::var("WTF_TEST_SITE")
        .ok()
        .filter(|s| !s.is_empty());
    assert!(domain == expected);
}

#[test]
fn web_activity_only_retains_http_hosts() {
    for raw in [
        "https://www.GitHub.com/owner/project?a=b#readme",
        "github.com/code",
        "http://github.com:8000",
    ] {
        assert_eq!(domain(raw).as_deref(), Some("github.com"));
    }
    for raw in [
        "chrome://settings",
        "file:///D:/secret.txt",
        "search phrase",
        "https://user:pass@private.test",
        "",
    ] {
        assert_eq!(domain(raw), None);
    }
    assert_eq!(domain("localhost:5173/app").as_deref(), Some("localhost"));
}

#[test]
fn rules_and_exclusions_match_host_boundaries() {
    let mut settings = Settings::default();
    settings.excluded.insert("site:example.org".into());
    assert!(settings.excluded("site:work.example.org"));
    assert!(!settings.excluded("site:anotherexample.org"));
    assert!(settings.productive("site:docs.github.com"));
    assert!(!settings.productive("site:unknown.test"));
    settings.rules.get_mut("site:github.com").unwrap().score = Some(-1);
    assert!(!settings.productive("site:docs.github.com"));
}

fn record(store: &Store, key: &str, start: i64, end: i64) -> Session {
    let mut s = Session::new(key.into(), start, false);
    s.end = end;
    store.save(&s).unwrap();
    s
}

#[test]
fn checkpoints_and_midnight_are_counted_once() {
    let store = Store::open(Path::new(":memory:")).unwrap();
    let mut s = record(&store, "app:code.exe", 80, 90);
    s.end = 130;
    store.save(&s).unwrap();
    store.save(&s).unwrap();
    assert_eq!(store.totals(0, 100).unwrap(), (20, 20));
    assert_eq!(store.totals(100, 200).unwrap(), (30, 30));
    assert_eq!(store.sessions(100, 200).unwrap()[0].start, 100);
    assert_eq!(store.sessions(0, 200).unwrap().len(), 1);
}

#[test]
fn idle_intervals_can_be_recovered_and_recategorized() {
    let mut store = Store::open(Path::new(":memory:")).unwrap();
    record(&store, "app:code.exe", 0, 30);
    let chat = record(&store, "app:telegram.exe", 30, 60);
    store.mark_idle(20).unwrap();
    assert_eq!(store.totals(0, 60).unwrap(), (20, 20));
    let rows = store.sessions(0, 60).unwrap();
    assert_eq!(rows.len(), 3);
    assert!(rows[0].idle && rows[1].idle && !rows[2].idle);
    assert_eq!((rows[1].start, rows[1].end), (20, 30));
    store
        .change(&chat.id, Some("app:telegram.exe"), 0, 60)
        .unwrap();
    assert_eq!(store.totals(0, 60).unwrap(), (50, 20));
    let mut updated = store.settings.clone();
    updated.rules.get_mut("app:telegram.exe").unwrap().category = "work".into();
    store.configure(updated).unwrap();
    assert_eq!(store.totals(0, 60).unwrap(), (50, 50));
    store.change(&chat.id, None, 0, 60).unwrap();
    assert_eq!(store.totals(0, 60).unwrap(), (20, 20));
}

#[test]
fn edits_at_midnight_leave_the_other_day_intact() {
    let mut store = Store::open(Path::new(":memory:")).unwrap();
    let row = record(&store, "app:code.exe", 80, 120);
    store.change(&row.id, None, 100, 200).unwrap();
    assert_eq!(store.totals(0, 200).unwrap(), (20, 20));
    let row = store.sessions(0, 100).unwrap().pop().unwrap();
    store
        .change(&row.id, Some("app:steam.exe"), 85, 90)
        .unwrap();
    assert_eq!(store.totals(0, 200).unwrap(), (20, 15));
}

#[test]
fn restart_keeps_pause_and_does_not_extend_old_sessions() {
    let path = std::env::temp_dir().join(format!("wtf-test-{}.sqlite3", uuid::Uuid::new_v4()));
    {
        let mut store = Store::open(&path).unwrap();
        record(&store, "app:code.exe", 100, 500);
        store.pause(7000).unwrap();
        let mut settings = store.settings.clone();
        settings.idle = 12;
        store.configure(settings).unwrap();
    }
    let store = Store::open(&path).unwrap();
    assert_eq!(store.paused, 7000);
    assert_eq!(store.settings.idle, 12);
    assert_eq!(store.totals(0, 9000).unwrap(), (400, 400));
    store.clear().unwrap();
    assert!(store.sessions(0, 9000).unwrap().is_empty());
    drop(store);
    std::fs::remove_file(path).unwrap();
}
