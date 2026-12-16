//! Local lyric worker. Only parses adjacent files, an optional user-selected
//! export folder, and the track's own tags. No network access.
use lofty::{
    file::{AudioFile, TaggedFileExt},
    id3::v2::{Frame, SyncTextContentType, SynchronizedTextFrame, TimestampFormat},
};
use lyric_api::{Bundle, Lookup, Sheet};
use lyric_format::{file, locate::candidates, parse};
use std::{io::Read, path::Path};

fn stamp(ms: u32) -> String {
    format!("{:02}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
}
fn synchronized(segments: &[(u32, String)]) -> Option<Sheet> {
    if segments.is_empty() || segments.len() > 48000 || segments.windows(2).any(|w| w[0].0 > w[1].0)
    {
        return None;
    }
    let split = segments.iter().any(|(_, s)| s.contains(['\n', '\r']));
    let mut lines = String::new();
    let mut begin = true;
    for (ms, s) in segments {
        if !split || s.starts_with(['\n', '\r']) {
            begin = true
        }
        let text = s.trim_matches(['\n', '\r']);
        if begin && !text.trim().is_empty() {
            lines.push_str(&format!("\n[{}]", stamp(*ms)));
            begin = false;
        }
        if !text.is_empty() {
            lines.push_str(&format!("<{}>{text}", stamp(*ms)));
        }
        if s.ends_with(['\n', '\r']) {
            begin = true
        }
    }
    let mut sheet = parse(&lines);
    // One timestamp for a complete row is a line cue, not a word sweep.
    for row in &mut sheet.cues {
        if row.words.len() == 1 && row.words[0].bytes == (0..row.text.len()) {
            row.words.clear();
        }
    }
    (sheet.valid() && !sheet.plain && !sheet.cues.is_empty()).then_some(sheet)
}
// Some downloaders emit a timed cache placeholder while the MP3 already
// contains the real lyric streams. Do not let that shadow music metadata.
fn usable(sheet: &Sheet) -> bool {
    if !sheet.valid() {
        return false;
    }
    let mut rows = sheet.cues.iter().filter(|c| !c.dots);
    let Some(only) = rows.next() else {
        return false;
    };
    if rows.next().is_some() {
        return true;
    }
    !matches!(
        only.text.trim().to_lowercase().as_str(),
        "暂无歌词"
            | "暫無歌詞"
            | "暂无歌词，欢迎求歌词"
            | "暂无歌词，欢迎贡献歌词"
            | "未找到歌词"
            | "no lyrics"
            | "no lyrics available"
    )
}

struct Stream {
    lang: [u8; 3],
    label: String,
    sheet: Sheet,
}
impl Stream {
    fn translated(&self) -> bool {
        [
            "translation",
            "translated",
            "翻译",
            "譯文",
            "訳文",
            "中文译",
            "译文",
        ]
        .iter()
        .any(|s| self.label.contains(s))
    }
    fn chinese(&self) -> bool {
        matches!(&self.lang, b"zho" | b"chi" | b"cmn")
    }
    fn mixed(&self) -> bool {
        ["bilingual", "双语", "雙語", "中日对照", "日中对照"]
            .iter()
            .any(|s| self.label.contains(s))
    }
}

// A SYLT frame is one stream. Frame order is not a language preference.
// Prefer the original-language stream over a bilingual compatibility copy.
// Only the optional translation worker decides how to pair timestamps.
fn select_streams(mut streams: Vec<Stream>) -> Option<Bundle> {
    let bilingual_ja = streams
        .iter()
        .any(|s| &s.lang == b"jpn" && !s.translated() && !s.mixed());
    let primary = streams
        .iter()
        .enumerate()
        .min_by_key(|(_, s)| {
            let original = s.label.contains("original") || s.label.contains("原文");
            (
                s.translated(),
                s.mixed(),
                !original,
                bilingual_ja && s.chinese(),
                !s.sheet.cues.iter().any(|c| c.words.len() > 1),
            )
        })?
        .0;
    let main = streams.remove(primary);
    let translation = streams
        .into_iter()
        .filter(|s| {
            !s.mixed()
                && !main.mixed()
                && !main.translated()
                && (s.translated() || (&main.lang == b"jpn" && s.chinese()))
        })
        .min_by_key(|s| (!s.chinese(), !s.translated()))
        .map(|s| s.sheet);
    Some(Bundle {
        sheet: main.sheet,
        translation,
    })
}

fn sylt(path: &Path) -> Option<Bundle> {
    if !path.extension()?.eq_ignore_ascii_case("mp3") {
        return None;
    }
    let mut f = std::fs::File::open(path).ok()?;
    let mp3 = lofty::mpeg::MpegFile::read_from(
        &mut f,
        lofty::config::ParseOptions::new()
            .read_properties(false)
            .read_cover_art(false),
    )
    .ok()?;
    let mut streams = Vec::new();
    let mut remaining = 8_000_000usize;
    for frame in mp3.id3v2()? {
        let Frame::Binary(data) = frame else { continue };
        if data.id().as_str() != "SYLT" || !(7..=2_000_000).contains(&data.data.len()) {
            continue;
        }
        if data.data.len() > remaining || streams.len() >= 16 {
            break;
        }
        remaining -= data.data.len();
        if let Ok(tag) = SynchronizedTextFrame::parse(&data.data, data.flags())
            && tag.timestamp_format == TimestampFormat::MS
            && tag.content_type == SyncTextContentType::Lyrics
            && let Some(sheet) = synchronized(&tag.content).filter(usable)
        {
            streams.push(Stream {
                lang: tag.language.map(|c| c.to_ascii_lowercase()),
                label: tag.description.unwrap_or_default().to_lowercase(),
                sheet,
            });
        }
    }
    select_streams(streams)
}
fn simple(sheet: Sheet) -> Bundle {
    Bundle {
        sheet,
        translation: None,
    }
}
fn source(path: &Path, manual: Option<&str>, info: &Lookup) -> Option<Bundle> {
    if let Some(manual) = manual {
        let selected = Path::new(manual);
        let ext = selected.extension()?.to_str()?.to_lowercase();
        return matches!(ext.as_str(), "lrc" | "ttml" | "yrc" | "txt")
            .then(|| file(selected))
            .flatten()
            .filter(usable)
            .map(simple);
    }
    let mut fallback = None;
    for candidate in candidates(path, info, &["ttml", "yrc", "lrc"]) {
        if let Some(sheet) = file(&candidate).filter(usable) {
            if !sheet.plain {
                return Some(simple(sheet));
            }
            fallback.get_or_insert(sheet);
        }
    }
    if let Some(bundle) = sylt(path) {
        return Some(bundle);
    }
    if let Ok(media) = lofty::read_from_path(path) {
        for tag in media.tags() {
            for raw in tag
                .get_strings(&lofty::tag::ItemKey::Lyrics)
                .filter(|r| r.len() <= 2_000_000)
            {
                let sheet = parse(raw);
                if !usable(&sheet) {
                    continue;
                }
                if !sheet.plain {
                    return Some(simple(sheet));
                }
                fallback.get_or_insert(sheet);
            }
        }
    }
    fallback.map(simple)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("load") {
        return Err("operation".into());
    }
    let path = args.next().ok_or("missing file")?;
    let info = serde_json::from_reader(std::io::stdin().take(65536)).unwrap_or_default();
    let bundle = source(Path::new(&path), args.next().as_deref(), &info).unwrap_or_default();
    serde_json::to_writer(std::io::stdout(), &bundle)?;
    Ok(())
}

#[test]
fn sylt_keeps_millisecond_lines() {
    let sheet = synchronized(&[
        (1210, "行".into()),
        (1550, "星".into()),
        (2500, "\n夜空".into()),
    ])
    .unwrap();
    assert_eq!(sheet.cues[0].text, "行星");
    assert_eq!(sheet.cues[0].words.len(), 2);
    assert_eq!(sheet.cues[1].start, 2.5);
    assert!(synchronized(&[(1210, "A".into()), (10, "B".into())]).is_none())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn track(lang: &[u8; 3], label: &str, text: &str) -> Stream {
        Stream {
            lang: *lang,
            label: label.into(),
            sheet: synchronized(&[(8000, text.into()), (12000, "2".into())]).unwrap(),
        }
    }
    #[test]
    fn separate_language_tracks_win_in_every_order() {
        for order in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let streams = order
                .into_iter()
                .map(|i| match i {
                    0 => track(b"zho", "chinese translation", "晨星"),
                    1 => track(b"jpn", "japanese", "明けの星"),
                    _ => track(b"jpn", "bilingual synced lyrics", "明けの星 / 晨星"),
                })
                .collect();
            let b = select_streams(streams).unwrap();
            assert_eq!(b.sheet.cues[1].text, "明けの星");
            assert_eq!(b.translation.unwrap().cues[1].text, "晨星");
            assert!(!b.sheet.plain && b.sheet.cues[1].words.is_empty());
        }
    }
    #[test]
    fn language_identifiers_work_without_track_descriptions() {
        let b = select_streams(vec![track(b"chi", "", "星星"), track(b"jpn", "", "ほし")]).unwrap();
        assert_eq!(b.sheet.cues[1].text, "ほし");
        assert_eq!(b.translation.unwrap().cues[1].text, "星星");
        let b = select_streams(vec![
            track(b"zho", "原文", "清晨 / 黄昏"),
            track(b"jpn", "translation", "訳"),
        ])
        .unwrap();
        assert_eq!(b.sheet.cues[1].text, "清晨 / 黄昏");
        assert_eq!(b.translation.unwrap().cues[1].text, "訳");
    }
    #[test]
    fn placeholders_do_not_hide_embedded_lyrics() {
        for cache_entry in [
            "[00:00.00]暂无歌词",
            "[00:05]暂无歌词",
            "No lyrics available",
            "",
        ] {
            assert!(!usable(&parse(cache_entry)));
        }
        assert!(usable(&parse("[00:02]夜と朝 / A/B")));
        assert!(usable(&parse("[00:00]暂无歌词\n[00:05]第二句")));
    }
}
