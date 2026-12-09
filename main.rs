use extra_audio::{Eq, Preset, parse};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};
use std::{
    error::Error,
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, Read},
    path::Path,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const HELP: &str = "EXTRA Audio | offline parametric EQ\n\n  extra-audio list-devices\n  extra-audio check PRESET.txt SAMPLE_RATE\n  extra-audio render PRESET.txt INPUT.wav OUTPUT.wav [--original]\n\nProtected gain is the default. --original preserves requested gain and may exceed full scale.\nOutput is a new 32-bit float WAV. Windows playback routing is unchanged.";

fn read_preset(path: &Path, rate: u32) -> Result<Preset> {
    let mut text = String::new();
    File::open(path)?.take(65537).read_to_string(&mut text)?;
    Ok(parse(&text, rate)?)
}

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

#[cfg(windows)]
fn list_devices() -> Result<()> {
    use windows::Win32::{
        Media::Audio::{DEVICE_STATE_ACTIVE, IMMDeviceEnumerator, MMDeviceEnumerator, eRender},
        System::Com::*,
    };
    // The CLI owns this apartment for the duration of enumeration. Drop all interfaces before uninitializing.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let enumeration = (|| -> Result<()> {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let endpoints = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            let count = endpoints.GetCount()?;
            println!("{count} active Windows render endpoint(s)");
            for index in 0..count {
                let id = endpoints.Item(index)?.GetId()?;
                let text = id.to_string();
                CoTaskMemFree(Some(id.0.cast()));
                println!("{}", text?);
            }
            Ok(())
        })();
        CoUninitialize();
        enumeration
    }
}

#[cfg(not(windows))]
fn list_devices() -> Result<()> {
    Err("Windows is required for render endpoint enumeration".into())
}

fn run(args: &[OsString]) -> Result<()> {
    match args {
        [] => println!("{HELP}"),
        [a] if a == "--help" || a == "-h" => println!("{HELP}"),
        [a] if a == "list-devices" => list_devices()?,
        [a, path, rate] if a == "check" => {
            let rate = rate.to_str().ok_or("invalid sample rate")?.parse()?;
            let preset = read_preset(path.as_ref(), rate)?;
            let eq = Eq::new(&preset, rate, 1, true)?;
            println!(
                "{} filters, {} Hz, requested {:+.2} dB, Protected trim {:+.2} dB, effective {:+.2} dB",
                preset.bands.len(),
                rate,
                preset.preamp,
                eq.trim_db,
                preset.preamp + eq.trim_db
            );
        }
        [a, p, i, o, rest @ ..]
            if a == "render"
                && (rest.is_empty() || (rest.len() == 1 && rest[0] == "--original")) =>
        {
            render(p.as_ref(), i.as_ref(), o.as_ref(), rest.is_empty())?
        }
        _ => return Err(HELP.into()),
    }
    Ok(())
}

fn main() {
    if let Err(e) = run(&std::env::args_os().skip(1).collect::<Vec<_>>()) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
