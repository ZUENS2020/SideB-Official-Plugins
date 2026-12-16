//! Import a local NetEase lyric response supplied by the user. This adapter
//! neither opens a running player nor handles cookies or account credentials.
use lyric_api::Bundle;
use lyric_format::{locate::candidates, parse};
use serde_json::Value;
use std::{io::Read, path::Path};

fn from_json(raw: &str) -> Option<Bundle> {
    let data: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    let data = data.get("data").filter(|v| v.is_object()).unwrap_or(&data);
    let field = |key: &str| {
        let v = &data[key];
        v.get("lyric")
            .and_then(Value::as_str)
            .or_else(|| v.as_str())
            .filter(|s| !s.trim().is_empty())
            .map(parse)
            .filter(|s| !s.cues.is_empty() && s.valid())
    };
    let sheet = field("yrc")
        .filter(|s| !s.plain)
        .or_else(|| field("lrc"))
        .or_else(|| field("lyric"))?;
    let translation = field("ytlrc")
        .or_else(|| field("tlyric"))
        .or_else(|| field("translation"));
    Some(Bundle { sheet, translation })
}
fn load(file: &Path) -> Option<Bundle> {
    if !file.extension()?.eq_ignore_ascii_case("json") {
        return None;
    }
    let mut raw = String::new();
    std::fs::File::open(file)
        .ok()?
        .take(4_000_001)
        .read_to_string(&mut raw)
        .ok()?;
    (raw.len() <= 4_000_000).then(|| from_json(&raw)).flatten()
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("load") {
        return Err("operation".into());
    }
    let path = args.next().ok_or("file")?;
    let bundle = if let Some(manual) = args.next() {
        load(Path::new(&manual))
    } else {
        let info = serde_json::from_reader(std::io::stdin().take(65536)).unwrap_or_default();
        candidates(
            Path::new(&path),
            &info,
            &[
                "netease.json",
                "cloudmusic.json",
                "ncm.json",
                "yrc.json",
                "json",
            ],
        )
        .iter()
        .filter_map(|file| load(file))
        .max_by_key(|b| {
            (
                !b.sheet.plain,
                b.sheet.cues.iter().any(|c| !c.words.is_empty()),
            )
        })
    };
    serde_json::to_writer(std::io::stdout(), &bundle.unwrap_or_default())?;
    Ok(())
}

#[test]
fn timed_export_is_preferred_and_translation_kept_separate() {
    let data=from_json(r#"{"data":{"lrc":{"lyric":"[00:01]普通"},"yrc":{"lyric":"[1000,1000](1000,500,0)今(1500,500,0)天"},"tlyric":{"lyric":"[00:01]Today"}}}"#).unwrap();
    assert_eq!(data.sheet.cues[0].words.len(), 2);
    assert_eq!(data.translation.unwrap().cues[0].text, "Today");
    assert!(from_json(r#"{"nolyric":true}"#).is_none());
}
