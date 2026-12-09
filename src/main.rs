use std::io::{BufReader, BufWriter, Read};

fn render(preset_path: &Path, input: &Path, output: &Path, protected: bool) -> Result<()> {
    let mut reader = WavReader::new(BufReader::with_capacity(64 * 1024, File::open(input)?))?;
    let spec = reader.spec();
    let preset = read_preset(preset_path, spec.sample_rate)?;
    let mut eq = Eq::new(&preset, spec.sample_rate, spec.channels, protected)?;
    let frames = reader.duration();
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)?;

    let write = (|| -> Result<f32> {
        let mut writer = WavWriter::new(
            BufWriter::with_capacity(64 * 1024, file),
            WavSpec {
                bits_per_sample: 32,
                sample_format: SampleFormat::Float,
                ..spec
            },
        )?;
        let channels = usize::from(spec.channels);
        let chunk_cap = 4096 * channels;
        let mut buf = Vec::with_capacity(chunk_cap);
        let mut peak = 0.0_f32;

        let mut flush_chunk = |chunk: &mut Vec<f64>| -> Result<()> {
            if chunk.is_empty() {
                return Ok(());
            }
            eq.process_interleaved(chunk)?;
            for &v in chunk.iter() {
                let y = v as f32;
                peak = peak.max(y.abs());
                writer.write_sample(y)?;
            }
            chunk.clear();
            Ok(())
        };

        match spec.sample_format {
            SampleFormat::Float => {
                for v in reader.samples::<f32>() {
                    buf.push(f64::from(v?));
                    if buf.len() == chunk_cap {
                        flush_chunk(&mut buf)?;
                    }
                }
            }
            SampleFormat::Int => {
                let inv_scale = 2_f64.powi(-(i32::from(spec.bits_per_sample) - 1));
                for v in reader.samples::<i32>() {
                    buf.push(f64::from(v?) * inv_scale);
                    if buf.len() == chunk_cap {
                        flush_chunk(&mut buf)?;
                    }
                }
            }
        }
        flush_chunk(&mut buf)?;
        writer.finalize()?;
        Ok(peak)
    })();

    let peak = match write {
        Ok(peak) => peak,
        Err(e) => {
            let _ = fs::remove_file(output);
            return Err(e);
        }
    };
    println!(
        "{frames} frames, {} channels, {} Hz, trim {:.2} dB, output peak {:.4} FS",
        spec.channels, spec.sample_rate, eq.trim_db, peak
    );
    if peak > 1.0 {
        eprintln!("Output exceeds full scale. Reduce playback gain before auditioning.");
    }
    Ok(())
}
