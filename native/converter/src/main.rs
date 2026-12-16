//! Optional read-only transcoding. stdout goes directly to the host.
//! An absolute executable from the system PATH is required. No downloads.
use serde_json::{Value, json};
use std::{
    env,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn tool(name: &str) -> Result<Command> {
    let name = format!("{name}{}", env::consts::EXE_SUFFIX);
    let bin = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .chain([
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/usr/local/bin"),
        ])
        .filter(|root| root.is_absolute())
        .map(|root| root.join(&name))
        .find(|p| p.is_file())
        .ok_or("FFmpeg unavailable")?;
    let mut cmd = Command::new(bin);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.stdin(Stdio::null()).stderr(Stdio::null()).args([
        "-v",
        "error",
        "-protocol_whitelist",
        "file,pipe",
        "-probesize",
        "8M",
    ]);
    Ok(cmd)
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let op = args.next().ok_or("command")?;
    let path = args.next().ok_or("path")?;
    if !Path::new(&path).is_absolute() || !Path::new(&path).is_file() {
        return Err("local input required".into());
    }
    match op.as_str() {
        "probe" => {
            let raw = tool("ffprobe")?
                .args([
                    "-show_entries",
                    "format=duration:format_tags=title,artist,album:stream_tags=title,artist,album",
                    "-select_streams",
                    "a:0",
                    "-of",
                    "json",
                    "-i",
                    &path,
                ])
                .output()?;
            if !raw.status.success() || raw.stdout.len() > 1024 * 1024 {
                return Err("bad media".into());
            }
            let data: Value = serde_json::from_slice(&raw.stdout)?;
            let tag = |k: &str| {
                [&data["format"]["tags"], &data["streams"][0]["tags"]]
                    .iter()
                    .find_map(|t| {
                        t.as_object()?
                            .iter()
                            .find(|(s, _)| s.eq_ignore_ascii_case(k))
                            .and_then(|(_, v)| v.as_str())
                    })
                    .unwrap_or("")
            };
            let seconds = data["format"]["duration"]
                .as_str()
                .and_then(|s| s.parse::<f32>().ok())
                .unwrap_or_default();
            serde_json::to_writer(
                io::stdout(),
                &json!({"title":tag("title"),"artist":tag("artist"),"album":tag("album"),"seconds":seconds}),
            )?;
        }
        "art" | "decode" => {
            let mut cmd = tool("ffmpeg")?;
            cmd.arg("-nostdin");
            if op == "decode" {
                let pos = args.next().ok_or("time")?.parse::<u64>()?;
                cmd.args([
                    "-ss",
                    &format!("{:.3}", pos as f64 / 1000.),
                    "-i",
                    &path,
                    "-vn",
                    "-map",
                    "0:a:0",
                    "-ac",
                    "2",
                    "-ar",
                    "48000",
                    "-f",
                    "f32le",
                    "pipe:1",
                ]);
                let mut out = io::stdout().lock();
                out.write_all(b"SBA2")?;
                out.write_all(&48000u32.to_le_bytes())?;
                out.write_all(&2u16.to_le_bytes())?;
                out.flush()?;
            } else {
                cmd.args([
                    "-i",
                    &path,
                    "-map",
                    "0:v:0",
                    "-c:v",
                    "copy",
                    "-frames:v",
                    "1",
                    "-f",
                    "image2pipe",
                    "pipe:1",
                ]);
            }
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                return Err(cmd.exec().into());
            }
            #[cfg(windows)]
            if !cmd.status()?.success() {
                return Err("decode failed".into());
            }
        }
        _ => return Err("operation".into()),
    }
    Ok(())
}
