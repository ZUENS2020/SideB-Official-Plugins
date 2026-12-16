//! Stereo 512-frame f32 LE blocks over inherited anonymous pipes.
use std::io::{self, Read, Write};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = io::stdin().lock();
    let mut output = io::stdout().lock();
    let mut word = [0; 4];
    input.read_exact(&mut word)?;
    let rate = u32::from_le_bytes(word);
    if !(8000..=384000).contains(&rate) {
        return Err("rate".into());
    }
    let path = std::env::current_exe()?.with_file_name("effect.vst3");
    let mut plugin = vst3_host::simple::load_plugin_with_settings(path, rate as f64, 512)?;
    input.read_exact(&mut word)?;
    let count = u32::from_le_bytes(word);
    if count > 512 {
        return Err("params".into());
    }
    for _ in 0..count {
        input.read_exact(&mut word)?;
        let id = u32::from_le_bytes(word);
        input.read_exact(&mut word)?;
        plugin.set_parameter(id, f32::from_le_bytes(word) as f64)?
    }
    plugin.start_processing()?;
    let mut buf = vst3_host::AudioBuffers::new(2, 2, 512, rate as f64);
    let mut bytes = [0u8; 4096];
    output.write_all(b"SBF1")?;
    output.flush()?;
    while input.read_exact(&mut bytes).is_ok() {
        for (i, x) in bytes.chunks_exact(4).enumerate() {
            buf.inputs[i % 2][i / 2] = f32::from_le_bytes(x.try_into().unwrap());
        }
        for o in &mut buf.outputs {
            o.fill(0.)
        }
        plugin.process_audio(&mut buf)?;
        for (i, x) in bytes.chunks_exact_mut(4).enumerate() {
            let y = buf.outputs[i % 2][i / 2];
            if !y.is_finite() {
                return Err("nonfinite".into());
            }
            x.copy_from_slice(&y.clamp(-8., 8.).to_le_bytes());
        }
        output.write_all(&bytes)?;
        output.flush()?;
    }
    plugin.stop_processing()?;
    Ok(())
}
