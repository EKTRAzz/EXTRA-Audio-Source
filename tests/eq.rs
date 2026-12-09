use extra_audio::{Eq, parse};
use std::f64::consts::TAU;

const ORIGINAL: &str = include_str!("../snippet.txt");

#[test]
fn fixture_and_protection_at_supported_rates() {
    for rate in [44100, 48000, 96000] {
        let p = parse(ORIGINAL, rate).unwrap();
        assert_eq!(p.preamp, 2.1);
        assert_eq!(p.bands.len(), 8);
        let eq = Eq::new(&p, rate, 2, true).unwrap();
        assert!(eq.trim_db < -15.0);
        assert_eq!(Eq::new(&p, rate, 2, false).unwrap().trim_db, 0.0);
    }
}

#[test]
fn invalid_input_reports_the_offending_line() {
    for bad in [
        "Preamp: 1 dB",
        "Filter: ON HPQ Fc 24000 Hz Q 1",
        "Filter: ON PK Fc 100 Hz Gain NaN dB Q 1",
        "Filter: ON HSC Fc 50 Hz Gain 3 dB Q 0",
        "Include: test",
    ] {
        assert!(
            parse(&format!("Preamp: 0 dB\n{bad}"), 48000)
                .unwrap_err()
                .contains("line 2")
        );
    }
    assert!(
        parse(
            &format!(
                "Preamp: 0 dB\n{}",
                "Filter: OFF HPQ Fc 20 Hz Q 1\n".repeat(65)
            ),
            48000
        )
        .is_err()
    );
}

#[test]
fn disabled_filter_preserves_the_signal() {
    let p = parse(
        "\u{feff}# comment\r\nPreamp: 0 dB\r\nFilter 3: OFF HPQ Fc 60 Hz Q 0.71",
        48000,
    )
    .unwrap();
    let mut eq = Eq::new(&p, 48000, 2, false).unwrap();
    assert_eq!(eq.sample(0, 0.75).unwrap(), 0.75);
    assert_eq!(eq.sample(1, 0.0).unwrap(), 0.0);
}

fn measured_gain(line: &str, hz: f64) -> f64 {
    let rate = 48000;
    let p = parse(&format!("Preamp: 0 dB\n{line}"), rate).unwrap();
    let mut eq = Eq::new(&p, rate, 2, false).unwrap();
    let (mut power_in, mut power_out) = (0.0, 0.0);
    for i in 0..rate {
        let x = (TAU * hz * f64::from(i) / f64::from(rate)).sin() * 0.1;
        let y = f64::from(eq.sample(0, x).unwrap());
        assert_eq!(eq.sample(1, 0.0).unwrap(), 0.0);
        if i >= rate / 2 {
            power_in += x * x;
            power_out += y * y;
        }
    }
    10.0 * (power_out / power_in).log10()
}

#[test]
fn measured_filter_gains_match_analytic_landmarks() {
    for (filter, expected) in [
        ("Filter: ON HPQ Fc 1000 Hz Q 0.70710678", -3.0103),
        ("Filter: ON PK Fc 1000 Hz Gain 6 dB Q 1.2", 6.0),
        ("Filter: ON HSC Fc 1000 Hz Gain 10 dB Q 0.71", 5.0),
    ] {
        assert!((measured_gain(filter, 1000.0) - expected).abs() < 0.01);
    }
}

#[test]
fn cli_renders_a_float_wav_and_protects_existing_files() {
    use std::{fs, process::Command};
    let folder = std::env::temp_dir().join(format!(
        "extra-audio-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&folder).unwrap();
    let preset = folder.join("eq.txt");
    let input = folder.join("in.wav");
    let output = folder.join("out.wav");
    fs::write(&preset, "Preamp: 0 dB").unwrap();
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: 48000,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(&input, spec).unwrap();
    for sample in [8192_i16, 0, -8192, 0] {
        writer.write_sample(sample).unwrap();
    }
    writer.finalize().unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_extra-audio"))
            .arg("render")
            .args([&preset, &input, &output])
            .arg("--original")
            .output()
            .unwrap()
    };
    assert!(run().status.success());
    let mut reader = hound::WavReader::open(&output).unwrap();
    assert_eq!(reader.spec().sample_format, hound::SampleFormat::Float);
    assert_eq!(
        reader
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap(),
        [0.25, 0.0, -0.25, 0.0]
    );
    drop(reader);
    let before = fs::read(&output).unwrap();
    assert!(!run().status.success());
    assert_eq!(fs::read(&output).unwrap(), before);
    fs::remove_file(preset).unwrap();
    fs::remove_file(input).unwrap();
    fs::remove_file(output).unwrap();
    fs::remove_dir(folder).unwrap();
}
