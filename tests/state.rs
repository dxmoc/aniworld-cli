//! Port of test_m8_state.py (the store part) plus Python-era file compatibility.

use aniworld_cli::models::{Episode, Series};
use aniworld_cli::state::Store;
use serde_json::{Value, json};

fn store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::new(dir.path().to_path_buf());
    (dir, store)
}

fn series(slug: &str) -> Series {
    Series { title: "Naruto".into(), slug: slug.into(), url: format!("https://x/anime/stream/{slug}") }
}

fn episode(season: u32, number: u32) -> Episode {
    Episode { series_slug: "naruto".into(), url: "u".into(), season, number, title: "T".into() }
}

#[test]
fn load_missing_returns_empty_skeleton() {
    let (_dir, store) = store();
    let data = store.load();
    assert_eq!(data["series"], json!({}));
    assert_eq!(data["version"], json!(1));
}

#[test]
fn record_and_get_progress_roundtrip() {
    let (_dir, store) = store();
    store.record(&series("naruto"), &episode(3, 12));
    let prog = store.get_progress("naruto").unwrap();
    assert_eq!(prog.season, Some(3));
    assert_eq!(prog.number, Some(12));
    assert_eq!(prog.label.as_deref(), Some("S03E12 – T"));
    assert_eq!(prog.title.as_deref(), Some("Naruto"));
    // Local time, seconds precision, like Python's isoformat(timespec="seconds").
    let u = prog.updated.as_bytes();
    assert_eq!(u.len(), 19, "{}", prog.updated);
    assert!(u.iter().enumerate().all(|(i, c)| match i {
        4 | 7 => *c == b'-',
        10 => *c == b'T',
        13 | 16 => *c == b':',
        _ => c.is_ascii_digit(),
    }));
}

#[test]
fn record_overwrites_previous_point() {
    let (_dir, store) = store();
    store.record(&series("naruto"), &episode(1, 1));
    store.record(&series("naruto"), &episode(1, 2));
    assert_eq!(store.get_progress("naruto").unwrap().number, Some(2));
}

#[test]
fn get_progress_unknown_is_none() {
    let (_dir, store) = store();
    assert_eq!(store.get_progress("does-not-exist"), None);
}

#[test]
fn list_entries_ordered_by_recency() {
    let (_dir, store) = store();
    let data = json!({
        "version": 1,
        "series": {
            "old": {"title": "Old", "url": "", "season": 1, "number": 1, "label": "S01E01", "updated": "2026-01-01T00:00:00"},
            "new": {"title": "New", "url": "", "season": 1, "number": 5, "label": "S01E05", "updated": "2026-07-01T00:00:00"},
        },
    });
    store.save(data.as_object().unwrap());
    let slugs: Vec<String> = store.list_entries().into_iter().map(|e| e.slug).collect();
    assert_eq!(slugs, ["new", "old"]);
}

#[test]
fn corrupt_file_is_treated_as_empty() {
    let (dir, store) = store();
    std::fs::write(dir.path().join("state.json"), "{ not json").unwrap();
    assert_eq!(store.load()["series"], json!({}));
    std::fs::write(dir.path().join("state.json"), r#"{"series": []}"#).unwrap();
    assert_eq!(store.load()["series"], json!({}));
}

/// What Python 0.4.x wrote: json.dump(data, ensure_ascii=False, indent=2).
const PYTHON_STATE: &str = r#"{
  "version": 1,
  "series": {
    "frieren": {
      "title": "Frieren – Beyond Journey’s End",
      "url": "https://aniworld.to/anime/stream/frieren",
      "season": 1,
      "number": 3,
      "label": "S01E03 – Ein \"Zauber\"",
      "updated": "2026-11-01T20:15:00",
      "note": "kept"
    },
    "naruto": {
      "title": "Naruto",
      "url": "u",
      "season": 0,
      "number": 2,
      "label": "Film 2",
      "updated": "2026-10-01T08:00:00"
    }
  },
  "extra": {
    "anime4k": "a-hq",
    "list": [
      1,
      2.5,
      null,
      true
    ],
    "empty": {},
    "tab": "a\tb\u001f"
  }
}"#;

#[test]
fn python_era_state_loads_and_saves_byte_identical() {
    let (dir, store) = store();
    let file = dir.path().join("state.json");
    std::fs::write(&file, PYTHON_STATE).unwrap();
    let entries = store.list_entries();
    assert_eq!(entries.iter().map(|e| e.slug.as_str()).collect::<Vec<_>>(), ["frieren", "naruto"]);
    assert_eq!(entries[0].title.as_deref(), Some("Frieren – Beyond Journey’s End"));
    assert_eq!(entries[1].season, Some(0));
    store.save(&store.load());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), PYTHON_STATE);
}

#[test]
fn record_keeps_unknown_keys_and_order() {
    let (dir, store) = store();
    let file = dir.path().join("state.json");
    std::fs::write(&file, PYTHON_STATE).unwrap();
    store.record(&series("naruto"), &episode(1, 4));
    store.record(&series("one-piece"), &episode(2, 1));
    let data: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let before: Value = serde_json::from_str(PYTHON_STATE).unwrap();
    assert_eq!(data["extra"], before["extra"]);
    assert_eq!(data["series"]["frieren"], before["series"]["frieren"]);
    let slugs: Vec<&String> = data["series"].as_object().unwrap().keys().collect();
    assert_eq!(slugs, ["frieren", "naruto", "one-piece"]); // replaced entries keep their place
    let naruto = &data["series"]["naruto"];
    let keys: Vec<&String> = naruto.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["title", "url", "season", "number", "label", "updated"]);
    assert_eq!(naruto["label"], json!("S01E04 – T"));
    assert!(!dir.path().join("state.json.tmp").exists());
}
