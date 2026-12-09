// เพิ่ม field `channels: usize` ใน struct Eq และเปลี่ยน state เป็นก้อนเดียว
pub struct Eq {
    filters: Vec<Coeff>,
    state: Vec<[f64; 2]>,
    channels: usize,
    gain: f64,
    pub trim_db: f64,
}

impl Coeff {
    #[inline]
    fn mag_sq_ratio(&self, phi: f64) -> f64 {
        let eval = |v: [f64; 3]| {
            let s = v[0] + v[1] + v[2];
            let p1 = v[0] * v[1] + v[1] * v[2] + 4.0 * v[0] * v[2];
            let p2 = 16.0 * v[0] * v[2];
            s * s - 4.0 * p1 * phi + p2 * phi * phi
        };
        eval(self.b) / eval([1.0, self.a[0], self.a[1]])
    }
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

        let trim_db = if protected {
            let response_ratio = |hz: f64| -> f64 {
                let phi = (0.5 * TAU * hz / rate as f64).sin().powi(2);
                filters.iter().fold(1.0_f64, |acc, f| acc * f.mag_sq_ratio(phi))
            };
            let nyquist = rate as f64 / 2.0;
            let mut grid = Vec::with_capacity(4100 + enabled.len());
            grid.push(0.0);
            grid.push(nyquist);
            let step = 10_f64.powf(7.0 / 4096.0);
            let mut freq = nyquist * 1e-7;
            for _ in 0..=4096 {
                grid.push(freq);
                freq *= step;
            }
            grid.extend(enabled.iter().map(|b| b.hz));
            grid.sort_by(f64::total_cmp);
            grid.dedup();

            let values: Vec<f64> = grid.iter().map(|&f| response_ratio(f)).collect();
            let mut peak_ratio = values.iter().copied().fold(0.0_f64, f64::max);
            for (i, triple) in values.windows(3).enumerate() {
                if triple[1] > triple[0] && triple[1] >= triple[2] {
                    let (mut lo, mut hi) = (grid[i], grid[i + 2]);
                    for _ in 0..22 {
                        let d = (hi - lo) / 3.0;
                        if response_ratio(lo + d) < response_ratio(hi - d) {
                            lo += d;
                        } else {
                            hi -= d;
                        }
                    }
                    peak_ratio = peak_ratio.max(response_ratio((lo + hi) * 0.5));
                }
            }
            let peak_db = 10.0 * peak_ratio.log10();
            if !peak_db.is_finite() {
                return Err("response exceeds numeric range".into());
            }
            (-1.0 - preset.preamp - peak_db).min(0.0)
        } else {
            0.0
        };

        let ch = usize::from(channels);
        let gain = 10_f64.powf((preset.preamp + trim_db) / 20.0);
        let state = vec![[0.0; 2]; ch * filters.len()];
        Ok(Self {
            filters,
            state,
            channels: ch,
            gain,
            trim_db,
        })
    }

    #[inline]
    pub fn sample(&mut self, channel: usize, input: f64) -> Result<f32, String> {
        let n = self.filters.len();
        let ch_state = self
            .state
            .get_mut(channel * n..(channel + 1) * n)
            .ok_or("invalid channel")?;
        let mut x = input * self.gain;
        for (f, z) in self.filters.iter().zip(ch_state) {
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

    pub fn process_interleaved(&mut self, buf: &mut [f64]) -> Result<(), String> {
        if buf.len() % self.channels != 0 {
            return Err("buffer length is not a multiple of channel count".into());
        }
        for s in buf.iter_mut() {
            *s *= self.gain;
        }
        let n = self.filters.len();
        for ch in 0..self.channels {
            let ch_state = &mut self.state[ch * n..(ch + 1) * n];
            for (f, z) in self.filters.iter().zip(ch_state) {
                let [b0, b1, b2] = f.b;
                let [a0, a1] = f.a;
                let (mut z0, mut z1) = (z[0], z[1]);
                for x in buf[ch..].iter_mut().step_by(self.channels) {
                    let inp = *x;
                    let out = b0 * inp + z0;
                    z0 = b1 * inp - a0 * out + z1;
                    z1 = b2 * inp - a1 * out;
                    *x = out;
                }
                z[0] = if z0.abs() < 1e-30 { 0.0 } else { z0 };
                z[1] = if z1.abs() < 1e-30 { 0.0 } else { z1 };
            }
        }
        if buf.iter().any(|s| !s.is_finite()) {
            return Err("non-finite sample encountered".into());
        }
        Ok(())
    }
}
