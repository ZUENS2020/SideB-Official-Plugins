use rodio::{Source, source::SeekError};
use sideb_media_api::Result;
use std::time::Duration;
use symphonia::core::{
    audio::SampleBuffer,
    codecs::{CodecParameters, Decoder},
    formats::{FormatReader, SeekMode, SeekTo},
    io::MediaSourceStream,
    probe::Hint,
    units::Time,
};
use symphonia::default::{get_codecs, get_probe};
pub struct Native {
    f: Box<dyn FormatReader>,
    dec: Box<dyn Decoder>,
    params: CodecParameters,
    id: u32,
    buf: SampleBuffer<f32>,
    i: usize,
    rate: u32,
    ch: u16,
}
impl Native {
    pub fn open(stream: impl symphonia::core::io::MediaSource + 'static) -> Result<Self> {
        let mss = MediaSourceStream::new(Box::new(stream), Default::default());
        let f = get_probe()
            .format(&Hint::new(), mss, &Default::default(), &Default::default())?
            .format;
        let track = f.default_track().ok_or("no audio")?;
        let id = track.id;
        let params = track.codec_params.clone();
        let dec = get_codecs().make(&params, &Default::default())?;
        let spec = symphonia::core::audio::SignalSpec::new(
            48000,
            symphonia::core::audio::Channels::FRONT_LEFT,
        );
        let mut s = Self {
            f,
            dec,
            params,
            id,
            buf: SampleBuffer::new(1, spec),
            i: 0,
            rate: 0,
            ch: 0,
        };
        s.refill()?;
        Ok(s)
    }
    fn refill(&mut self) -> Result<()> {
        for _ in 0..64 {
            let packet = self.f.next_packet()?;
            if packet.track_id() != self.id {
                continue;
            }
            let Ok(b) = self.dec.decode(&packet) else {
                continue;
            };
            let spec = *b.spec();
            self.ch = spec.channels.count() as u16;
            self.rate = spec.rate;
            if self.ch == 0 || self.rate == 0 {
                return Err("invalid audio".into());
            }
            if self.buf.capacity() < b.capacity() * self.ch as usize {
                self.buf = SampleBuffer::new(b.capacity() as u64, spec)
            }
            self.buf.copy_interleaved_ref(b);
            self.i = 0;
            if !self.buf.samples().is_empty() {
                return Ok(());
            }
        }
        Err("invalid frames".into())
    }
}
impl Iterator for Native {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.i >= self.buf.samples().len() {
            self.refill().ok()?
        }
        let s = self.buf.samples()[self.i];
        self.i += 1;
        Some(s)
    }
}
impl Source for Native {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        rodio::ChannelCount::new(self.ch).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        rodio::SampleRate::new(self.rate).unwrap()
    }
    fn total_duration(&self) -> Option<Duration> {
        let t = self.params.time_base?.calc_time(self.params.n_frames?);
        Some(Duration::from_secs_f64(t.seconds as f64 + t.frac))
    }
    fn try_seek(&mut self, pos: Duration) -> std::result::Result<(), SeekError> {
        let at = self
            .f
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::from(pos.as_secs_f64()),
                    track_id: Some(self.id),
                },
            )
            .map_err(|e| SeekError::Other(std::sync::Arc::new(e)))?;
        self.dec.reset();
        self.i = self.buf.samples().len();
        let skip = at.required_ts.saturating_sub(at.actual_ts);
        let frames = if let Some(tb) = self.params.time_base {
            let t = tb.calc_time(skip);
            ((t.seconds as f64 + t.frac) * self.rate as f64) as usize
        } else {
            skip as usize
        };
        let mut left = frames.saturating_mul(self.ch as usize);
        while left > 0 {
            self.refill().map_err(|e| {
                SeekError::Other(std::sync::Arc::new(std::io::Error::other(e.to_string())))
            })?;
            self.i = left.min(self.buf.samples().len());
            left -= self.i;
        }
        Ok(())
    }
}
