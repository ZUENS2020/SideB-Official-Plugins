//! Local translation alignment only. Never sends lyrics to a service.
use lyric_api::{Bundle, Sheet};
use lyric_format::{file, sibling};
use std::{io::Read, path::Path};

fn align(sheet: &mut Sheet, translation: &Sheet) {
    if sheet.plain || translation.plain || !translation.valid() {
        return;
    }
    for c in &mut sheet.cues {
        if c.dots || c.backing || !c.secondary.is_empty() {
            continue;
        }
        let start = translation
            .cues
            .partition_point(|x| x.start < c.start - 0.08);
        if let Some(line) = translation.cues[start..]
            .iter()
            .take_while(|x| x.start < c.start + 0.08)
            .filter(|x| {
                !x.backing && !x.dots && c.text != x.text && (x.start - c.start).abs() < 0.08
            })
            .min_by(|x, y| {
                (x.start - c.start)
                    .abs()
                    .total_cmp(&(y.start - c.start).abs())
            })
        {
            c.secondary = line.text.clone();
        }
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("align") {
        return Err("operation".into());
    }
    let path = args.next().ok_or("file")?;
    let mut bundle: Bundle = serde_json::from_reader(std::io::stdin().take(16 * 1024 * 1024))?;
    if !bundle.sheet.valid() {
        return Err("sheet".into());
    }
    if let Some(other) = ["t.lrc", "translated.lrc", "trans.lrc"]
        .iter()
        .find_map(|s| file(&sibling(Path::new(&path), s)))
    {
        align(&mut bundle.sheet, &other);
    }
    if let Some(other) = bundle.translation {
        align(&mut bundle.sheet, &other)
    }
    serde_json::to_writer(std::io::stdout(), &bundle.sheet)?;
    Ok(())
}
#[test]
fn nearest_line_within_eighty_milliseconds_only() {
    use lyric_format::parse;
    let mut s = parse("[00:00.20]Sun\n[00:03.00]Moon\n[00:08.00]Stars");
    let other = parse("[00:00.25]太阳\n[00:03.23]错误\n[00:08.02]星星");
    align(&mut s, &other);
    let text = s
        .cues
        .iter()
        .filter(|c| !c.dots)
        .map(|c| c.secondary.as_str())
        .collect::<Vec<_>>();
    assert_eq!(text, ["太阳", "", "星星"]);
}
