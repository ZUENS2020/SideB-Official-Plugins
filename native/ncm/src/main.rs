use aes::{
    Aes128,
    cipher::{BlockDecrypt, KeyInit},
};
use base64::Engine;
use rodio::Source;
use sideb_media_api::{Result, Track};
mod native;
use native::Native;
use serde_json::Value;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    time::Duration,
};

fn number(f: &mut File) -> io::Result<u32> {
    let mut b = [0; 4];
    f.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}
fn blob(f: &mut File, max: u32, x: u8) -> Result<Vec<u8>> {
    let n = number(f)?;
    if n > max {
        return Err("oversize block".into());
    }
    let mut b = vec![0; n as usize];
    f.read_exact(&mut b)?;
    for v in &mut b {
        *v ^= x
    }
    Ok(b)
}
fn decrypt(mut b: Vec<u8>, key: &[u8; 16]) -> Result<Vec<u8>> {
    if b.is_empty() || b.len() % 16 != 0 {
        return Err("block length".into());
    }
    let aes = Aes128::new(key.into());
    for c in b.chunks_exact_mut(16) {
        aes.decrypt_block(c.into())
    }
    let n = *b.last().unwrap() as usize;
    if !(1..=16).contains(&n) || !b[b.len() - n..].iter().all(|&x| x == n as u8) {
        return Err("padding".into());
    }
    b.truncate(b.len() - n);
    Ok(b)
}
pub struct Stream {
    f: File,
    base: u64,
    mask: Option<[u8; 256]>,
    pos: u64,
}
impl Read for Stream {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.f.read(out)?;
        if let Some(m) = &self.mask {
            for (i, b) in out[..n].iter_mut().enumerate() {
                *b ^= m[(i + self.pos as usize) & 255]
            }
        }
        self.pos += n as u64;
        Ok(n)
    }
}
impl Seek for Stream {
    fn seek(&mut self, p: SeekFrom) -> io::Result<u64> {
        let offset = match p {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.pos.checked_add_signed(n),
            SeekFrom::End(n) => {
                (self.f.metadata()?.len().saturating_sub(self.base)).checked_add_signed(n)
            }
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        self.f.seek(SeekFrom::Start(
            offset
                .checked_add(self.base)
                .ok_or(io::ErrorKind::InvalidInput)?,
        ))?;
        self.pos = offset;
        Ok(offset)
    }
}
fn open(path: &str, art: bool) -> Result<(Stream, Value, Vec<u8>)> {
    let mut f = File::open(path)?;
    let mut header = [0; 10];
    f.read_exact(&mut header)?;
    if &header[..8] != b"CTENFDAM" {
        return Err("NCM header".into());
    }
    let raw = decrypt(blob(&mut f, 4096, 0x64)?, b"hzHRAmso5kInbaxW")?;
    let k = raw
        .strip_prefix(b"neteasecloudmusic")
        .filter(|k| !k.is_empty())
        .ok_or("NCM version")?;
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0;
    for i in 0..256 {
        j = (j + s[i] as usize + k[i % k.len()] as usize) & 255;
        s.swap(i, j)
    }
    let mask = std::array::from_fn(|i| {
        let a = s[(i + 1) & 255] as usize;
        s[(a + s[(i + 1 + a) & 255] as usize) & 255]
    });
    let b = blob(&mut f, 4194304, 0x63)?;
    let meta = b
        .get(22..)
        .and_then(|v| base64::engine::general_purpose::STANDARD.decode(v).ok())
        .and_then(|v| decrypt(v, b"#14ljk_!\x5c]&0U<'(").ok())
        .and_then(|v| serde_json::from_slice::<Value>(&v[v.iter().position(|&x| x == 123)?..]).ok())
        .unwrap_or_default();
    f.seek(SeekFrom::Current(5))?;
    let frame = number(&mut f)?;
    let n = number(&mut f)?;
    let base = f.stream_position()? + frame.max(n) as u64;
    if n > 33554432 || base >= f.metadata()?.len() {
        return Err("NCM image".into());
    }
    let mut pic = vec![0; if art { n as usize } else { 0 }];
    f.read_exact(&mut pic)?;
    f.seek(SeekFrom::Start(base))?;
    Ok((
        Stream {
            f,
            base,
            mask: Some(mask),
            pos: 0,
        },
        meta,
        pic,
    ))
}
impl symphonia::core::io::MediaSource for Stream {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        Some(self.f.metadata().ok()?.len().checked_sub(self.base)?)
    }
}

fn probe(stream: Stream, m: Value) -> Track {
    let mut t = Track::default();
    let m = m.get("mainMusic").unwrap_or(&m);
    if let Some(v) = m["musicName"].as_str() {
        t.title = v.into()
    }
    t.artist = m["artist"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|x| x[0].as_str().or(x.as_str()))
        .collect::<Vec<_>>()
        .join(" / ");
    t.album = m["album"].as_str().unwrap_or("").into();
    t.seconds = m["duration"].as_f64().unwrap_or_default() as f32 / 1000.;

    if t.seconds <= 0.
        && let Ok(src) = Native::open(stream)
    {
        t.seconds = src.total_duration().unwrap_or_default().as_secs_f32();
    }

    t
}

fn main() -> Result<()> {
    use std::io::Write;
    let mut args = std::env::args().skip(1);
    let op = args.next().ok_or("command")?;
    if op == "probe-batch" {
        let files: Vec<String> = serde_json::from_reader(io::stdin().take(8 * 1024 * 1024))?;
        if files.len() > 64 {
            return Err("batch limit".into());
        }
        // A corrupt file must not invalidate the remaining rows or their ordering.
        let tags = files
            .into_iter()
            .map(|file| {
                open(&file, false)
                    .ok()
                    .map(|(stream, m, _)| probe(stream, m))
            })
            .collect::<Vec<_>>();
        serde_json::to_writer(io::stdout().lock(), &tags)?;
        return Ok(());
    }
    let path = args.next().ok_or("path")?;
    let (stream, m, pic) = open(&path, op == "art")?;
    let mut out = io::BufWriter::with_capacity(32768, io::stdout().lock());
    match op.as_str() {
        "art" => out.write_all(&pic)?,
        "probe" => {
            let t = probe(stream, m);
            serde_json::to_writer(&mut out, &t)?;
        }
        "decode" => {
            let mut src = Native::open(stream)?;
            let pos = args.next().ok_or("time")?.parse::<u64>()?;
            if pos > 0 {
                src.try_seek(Duration::from_millis(pos))?;
            }
            out.write_all(b"SBA2")?;
            out.write_all(&src.sample_rate().get().to_le_bytes())?;
            out.write_all(&src.channels().get().to_le_bytes())?;
            for sample in src {
                out.write_all(&sample.to_le_bytes())?;
            }
        }
        _ => return Err("operation".into()),
    }
    out.flush()?;
    Ok(())
}
