use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    HighPass,
    Peak,
    HighShelf,
}

#[derive(Clone, Debug)]
pub struct Band {
    pub enabled: bool,
    pub shape: Shape,
    pub hz: f64,
    pub db: f64,
    pub q: f64,
}

#[derive(Debug)]
pub struct Preset {
    pub preamp: f64,
    pub bands: Vec<Band>,
}

fn number(s: &str) -> Result<f64, String> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("expected a finite number, got {s}"))
}

fn parse_band(label: &str, value: &str, rate: u32) -> Result<Band, String> {
    let label: Vec<_> = label.split_whitespace().collect();
    if !matches!(label.as_slice(), ["Filter"])
        && !matches!(label.as_slice(), ["Filter", n] if n.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("invalid filter label".into());
    }
    let tokens: Vec<_> = value.split_whitespace().collect();
    let (switch, shape, hz, db, q) = match tokens.as_slice() {
        [s, "HPQ", "Fc", f, "Hz", "Q", q] => (s, Shape::HighPass, f, 0.0, q),
        [s, kind, "Fc", f, "Hz", "Gain", g, "dB", "Q", q] => {
            let shape = match *kind {
                "PK" => Shape::Peak,
                "HSC" => Shape::HighShelf,
                _ => return Err("unsupported filter type".into()),
            };
            (s, shape, f, number(g)?, q)
        }
        _ => return Err("expected HPQ, PK, or HSC filter parameters".into()),
    };
    let enabled = match *switch {
        "ON" => true,
        "OFF" => false,
        _ => return Err("expected ON or OFF".into()),
    };
    let band = Band {
        enabled,
        shape,
        hz: number(hz)?,
        db,
        q: number(q)?,
    };
    if band.hz <= 0.0 || band.hz >= rate as f64 / 2.0 || band.q <= 0.0 {
        return Err("Fc must be between zero and Nyquist, and Q must be positive".into());
    }
    Coeff::new(&band, rate)?;
    Ok(band)
}

pub fn parse(text: &str, rate: u32) -> Result<Preset, String> {
    if text.len() > 65536 || rate == 0 {
        return Err("invalid sample rate or preset exceeds 64 KiB".into());
    }
    let mut preamp = None;
    let mut device_seen = false;
    let mut bands = Vec::new();
    for (index, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let result = (|| -> Result<(), String> {
            if line.len() > 4096 {
                return Err("line exceeds 4 KiB".into());
            }
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                return Ok(());
            }
            let (label, value) = line.split_once(':').ok_or("missing colon")?;
            let value = value.trim();
            match label.trim() {
                "Device" if !device_seen && !value.is_empty() => device_seen = true,
                "Preamp" if preamp.is_none() => {
                    let db = number(
                        value
                            .strip_suffix("dB")
                            .ok_or("expected preamp in dB")?
                            .trim(),
                    )?;
                    let linear = 10_f64.powf(db / 20.0);
                    if !linear.is_finite() || linear == 0.0 {
                        return Err("preamp exceeds numeric range".into());
                    }
                    preamp = Some(db);
                }
                key if key.starts_with("Filter") && bands.len() < 64 => {
                    bands.push(parse_band(key, value, rate)?)
                }
                _ => return Err(
                    "unknown or repeated directive, empty device hint, or filter limit exceeded"
                        .into(),
                ),
            }
            Ok(())
        })();
        result.map_err(|e| format!("line {}: {e}", index + 1))?;
    }
    Ok(Preset {
        preamp: preamp.ok_or("missing Preamp")?,
        bands,
    })
}

#[derive(Clone, Copy)]
struct Coeff {
    b: [f64; 3],
    a: [f64; 2],
}

impl Coeff {
    fn new(band: &Band, rate: u32) -> Result<Self, String> {
        let (s, c) = (TAU * band.hz / rate as f64).sin_cos();
        let alpha = s / (2.0 * band.q);
        let gain = 10_f64.powf(band.db / 40.0);
        let (b, a) = match band.shape {
            Shape::HighPass => (
                [(1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0],
                [1.0 + alpha, -2.0 * c, 1.0 - alpha],
            ),
            Shape::Peak => (
                [1.0 + alpha * gain, -2.0 * c, 1.0 - alpha * gain],
                [1.0 + alpha / gain, -2.0 * c, 1.0 - alpha / gain],
            ),
            Shape::HighShelf => {
                let sum = gain + 1.0;
                let diff = gain - 1.0;
                let t = 2.0 * gain.sqrt() * alpha;
                (
                    [
                        gain * (sum + diff * c + t),
                        -2.0 * gain * (diff + sum * c),
                        gain * (sum + diff * c - t),
                    ],
                    [
                        sum - diff * c + t,
                        2.0 * (diff - sum * c),
                        sum - diff * c - t,
                    ],
                )
            }
        };
        let b = b.map(|x| x / a[0]);
        let a = [a[1] / a[0], a[2] / a[0]];
        if b.iter().chain(&a).any(|v| !v.is_finite())
            || a[1].abs() >= 1.0
            || 1.0 + a[0] + a[1] <= 0.0
            || 1.0 - a[0] + a[1] <= 0.0
        {
            return Err("unstable filter or coefficient overflow".into());
        }
        Ok(Self { b, a })
    }

    fn db(&self, w: f64) -> f64 {
        let (s, c) = w.sin_cos();
        let (s2, c2) = (2.0 * w).sin_cos();
        let magnitude = |v: [f64; 3]| (v[0] + v[1] * c + v[2] * c2).hypot(v[1] * s + v[2] * s2);
        20.0 * (magnitude(self.b) / magnitude([1.0, self.a[0], self.a[1]])).log10()
    }
}

pub struct Eq {
    filters: Vec<Coeff>,
    state: Vec<Vec<[f64; 2]>>,
    gain: f64,
    pub trim_db: f64,
}

impl Eq {
    pub fn new(preset: &Preset, rate: u32, channels: u16, protected: bool) -> Result<Self, String> {
        if rate == 0 || channels == 0 {
            return Err("invalid audio format".into());
        }
        let enabled: Vec<_> = preset.bands.iter().filter(|b| b.enabled).collect();
        let filters = enabled
            .iter()
            .map(|b| Coeff::new(b, rate))
            .collect::<Result<Vec<_>, _>>()?;
        let response = |hz| {
            filters
                .iter()
                .map(|f| f.db(TAU * hz / rate as f64))
                .sum::<f64>()
        };
        let nyquist = rate as f64 / 2.0;
        let mut grid = vec![0.0, nyquist];
        grid.extend((0..=4096).map(|i| nyquist * 10_f64.powf(-7.0 + 7.0 * i as f64 / 4096.0)));
        grid.extend(enabled.iter().map(|b| b.hz));
        grid.sort_by(f64::total_cmp);
        grid.dedup();
        let values: Vec<_> = grid.iter().map(|&f| response(f)).collect();
        let mut peak = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        for (i, triple) in values.windows(3).enumerate() {
            if triple[1] > triple[0] && triple[1] >= triple[2] {
                let (mut lo, mut hi) = (grid[i], grid[i + 2]);
                for _ in 0..22 {
                    let d = (hi - lo) / 3.0;
                    if response(lo + d) < response(hi - d) {
                        lo += d;
                    } else {
                        hi -= d;
                    }
                }
                peak = peak.max(response((lo + hi) / 2.0));
            }
        }
        if !peak.is_finite() {
            return Err("response exceeds numeric range".into());
        }
        let trim_db = if protected {
            (-1.0 - preset.preamp - peak).min(0.0)
        } else {
            0.0
        };
        let gain = 10_f64.powf((preset.preamp + trim_db) / 20.0);
        let state = vec![vec![[0.0; 2]; filters.len()]; usize::from(channels)];
        Ok(Self {
            filters,
            state,
            gain,
            trim_db,
        })
    }

    pub fn sample(&mut self, channel: usize, input: f64) -> Result<f32, String> {
        let mut x = input * self.gain;
        for (f, z) in self
            .filters
            .iter()
            .zip(self.state.get_mut(channel).ok_or("invalid channel")?)
        {
            let out = f.b[0] * x + z[0];
            z[0] = f.b[1] * x - f.a[0] * out + z[1];
            z[1] = f.b[2] * x - f.a[1] * out;
            x = out;
        }
        let out = x as f32;
        if !out.is_finite() {
            return Err("non-finite sample encountered".into());
        }
        Ok(out)
    }
}
