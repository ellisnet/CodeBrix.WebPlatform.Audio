//! A small radix-2 FFT (our own; no crate): iterative, in place, with the twiddle factors and the
//! bit-reversal order computed once per size.

use std::f64::consts::PI;

/// A forward FFT of one power-of-two size.
#[derive(Clone, Debug)]
pub struct Fft {
    size: usize,
    cos: Vec<f32>,
    sin: Vec<f32>,
    reversed: Vec<u32>,
}

impl Fft {
    /// An FFT of `size` points. None unless `size` is a power of two of at least 2.
    pub fn new(size: usize) -> Option<Fft> {
        if size < 2 || !size.is_power_of_two() {
            return None;
        }
        let bits = size.trailing_zeros();
        let reversed = (0..size as u32).map(|i| i.reverse_bits() >> (32 - bits)).collect();
        let cos = (0..size / 2).map(|k| (2.0 * PI * k as f64 / size as f64).cos() as f32).collect();
        let sin = (0..size / 2).map(|k| (-2.0 * PI * k as f64 / size as f64).sin() as f32).collect();
        Some(Fft { size, cos, sin, reversed })
    }

    /// The number of points.
    pub fn size(&self) -> usize {
        self.size
    }

    /// Transforms `re` and `im` (each `size` long) in place: X\[k\] = sum x\[n\] e^(-2 pi i k n / N).
    pub fn transform(&self, re: &mut [f32], im: &mut [f32]) {
        let n = self.size;
        assert!(re.len() == n && im.len() == n, "the buffers must be the FFT's size");
        for (i, &j) in self.reversed.iter().enumerate() {
            let j = j as usize;
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut length = 2;
        while length <= n {
            let half = length / 2;
            let step = n / length;
            for start in (0..n).step_by(length) {
                for k in 0..half {
                    let (wr, wi) = (self.cos[k * step], self.sin[k * step]);
                    let (a, b) = (start + k, start + k + half);
                    let tr = re[b] * wr - im[b] * wi;
                    let ti = re[b] * wi + im[b] * wr;
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            length *= 2;
        }
    }

    /// The magnitudes |X\[k\]| for k = 0 .. size/2 of a real signal (`input` is `size` long), into
    /// `magnitudes` (size/2 + 1 long), using `re` and `im` as scratch (each `size` long).
    pub fn magnitudes(&self, input: &[f32], re: &mut [f32], im: &mut [f32], magnitudes: &mut [f32]) {
        re.copy_from_slice(input);
        im.iter_mut().for_each(|v| *v = 0.0);
        self.transform(re, im);
        for (k, m) in magnitudes.iter_mut().enumerate().take(self.size / 2 + 1) {
            *m = (re[k] * re[k] + im[k] * im[k]).sqrt();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_powers_of_two_are_accepted() {
        assert!(Fft::new(1024).is_some());
        assert!(Fft::new(1000).is_none());
        assert!(Fft::new(1).is_none());
    }

    #[test]
    fn a_sine_on_a_bin_gives_one_peak_of_half_the_size_times_its_amplitude() {
        let n = 256;
        let fft = Fft::new(n).unwrap();
        let input: Vec<f32> = (0..n).map(|i| (0.5 * (2.0 * PI * 10.0 * i as f64 / n as f64).sin()) as f32).collect();
        let (mut re, mut im, mut mags) = (vec![0.0; n], vec![0.0; n], vec![0.0; n / 2 + 1]);
        fft.magnitudes(&input, &mut re, &mut im, &mut mags);
        assert!((mags[10] - 0.5 * n as f32 / 2.0).abs() < 1e-2);
        for (k, m) in mags.iter().enumerate() {
            if k != 10 {
                assert!(*m < 1e-2, "bin {k}: {m}");
            }
        }
    }

    #[test]
    fn the_transform_matches_the_direct_sum() {
        let n = 32;
        let fft = Fft::new(n).unwrap();
        let x: Vec<f32> = (0..n).map(|i| ((i * 7 % 11) as f32 - 5.0) / 5.0).collect();
        let (mut re, mut im) = (x.clone(), vec![0.0; n]);
        fft.transform(&mut re, &mut im);
        for k in 0..n {
            let (mut sr, mut si) = (0.0f64, 0.0f64);
            for (i, v) in x.iter().enumerate() {
                let angle = -2.0 * PI * (k * i) as f64 / n as f64;
                sr += *v as f64 * angle.cos();
                si += *v as f64 * angle.sin();
            }
            assert!((re[k] as f64 - sr).abs() < 1e-4 && (im[k] as f64 - si).abs() < 1e-4, "bin {k}");
        }
    }
}
