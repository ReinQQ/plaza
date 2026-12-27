//! Only the blocking decoder produces PCM. The CPAL callback never waits for it.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use cpal::{
    FromSample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use ringbuf::{
    HeapCons, HeapProd, HeapRb,
    traits::{Consumer, Observer, Producer, Split},
};
use tokio::sync::watch;

use super::{Result, Shared};

type Frame = [f32; 2];

#[derive(Default)]
pub(super) struct Activity {
    pub frames: AtomicU64,
    pub failed: AtomicBool,
}

pub(super) struct Output {
    _stream: cpal::Stream,
    queue: HeapProd<Frame>,
    resampler: Resampler,
}

impl Output {
    pub fn open(state: Shared, activity: Arc<Activity>) -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no default audio output")?;
        let supported = device.default_output_config()?;
        let config = supported.config();
        let rate = config.sample_rate;
        if !(8000..=384000).contains(&rate) || config.channels == 0 {
            return Err("unsupported device configuration".into());
        }
        let (queue, input) = HeapRb::<Frame>::new(rate as usize).split();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>,
            SampleFormat::I16 => build::<i16>,
            SampleFormat::U16 => build::<u16>,
            SampleFormat::I32 => build::<i32>,
            SampleFormat::F64 => build::<f64>,
            format => return Err(format!("unsupported output sample format: {format}").into()),
        }(&device, config, input, state, activity)?;
        stream.play()?;
        Ok(Self {
            _stream: stream,
            queue,
            resampler: Resampler::new(rate),
        })
    }

    pub fn write(&mut self, pcm: &[f32], channels: usize, rate: u32, stop: &watch::Receiver<()>) {
        for frame in pcm.chunks_exact(channels) {
            let pair = [frame[0], frame[channels - 1]];
            let previous = self.resampler.previous.replace(pair).unwrap_or(pair);
            while let Some(out) = self.resampler.interpolate(previous, pair, rate) {
                while self.queue.try_push(out).is_err() {
                    if stop.has_changed().is_err() {
                        return;
                    }
                    thread::sleep(Duration::from_millis(4));
                }
            }
        }
    }
}

// Carry a fractional position and the preceding sample across packet boundaries.
// Radio streams can be 44.1 kHz even when the device only accepts 48 kHz.
struct Resampler {
    output_rate: u32,
    phase: u32,
    previous: Option<Frame>,
}

impl Resampler {
    fn new(output_rate: u32) -> Self {
        Self {
            output_rate,
            phase: 0,
            previous: None,
        }
    }

    fn interpolate(&mut self, a: Frame, b: Frame, input_rate: u32) -> Option<Frame> {
        if self.phase >= self.output_rate {
            self.phase -= self.output_rate;
            return None;
        }
        let t = self.phase as f32 / self.output_rate as f32;
        self.phase += input_rate;
        Some(std::array::from_fn(|i| a[i] + t * (b[i] - a[i])))
    }
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    mut input: HeapCons<Frame>,
    state: Shared,
    activity: Arc<Activity>,
) -> std::result::Result<cpal::Stream, cpal::Error> {
    let channels = config.channels as usize;
    let prefill = config.sample_rate as usize / 5;
    let mut buffering = true;
    let errors = activity.clone();
    device.build_output_stream(
        config,
        move |out: &mut [T], _| {
            let gain = state.load().gain();
            if buffering && input.occupied_len() >= prefill {
                buffering = false;
            }
            let mut played = 0;
            for frame in out.chunks_exact_mut(channels) {
                frame.fill(T::EQUILIBRIUM);
                if buffering {
                    continue;
                }
                let Some([l, r]) = input.try_pop() else {
                    buffering = true;
                    continue;
                };
                played += 1;
                if channels == 1 {
                    frame[0] = T::from_sample(((l + r) * 0.5 * gain).clamp(-1., 1.));
                } else {
                    frame[0] = T::from_sample((l * gain).clamp(-1., 1.));
                    frame[1] = T::from_sample((r * gain).clamp(-1., 1.));
                }
            }
            activity.frames.fetch_add(played, Ordering::Relaxed);
        },
        move |e| {
            if !matches!(
                e.kind(),
                cpal::ErrorKind::Xrun
                    | cpal::ErrorKind::RealtimeDenied
                    | cpal::ErrorKind::DeviceChanged
            ) {
                errors.failed.store(true, Ordering::Relaxed);
            }
        },
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_count_does_not_drift() {
        for (src, dst) in [(44100, 48000), (48000, 44100), (44100, 44100)] {
            let mut converter = Resampler::new(dst);
            let mut count = 0;
            for _ in 0..src {
                while let Some(frame) = converter.interpolate([0.0, 1.0], [1.0, 0.0], src) {
                    assert!((frame[0] + frame[1] - 1.).abs() < 1e-6);
                    count += 1;
                }
            }
            assert_eq!(count, dst);
        }
    }
}
