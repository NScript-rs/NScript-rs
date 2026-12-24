// SPDX-License-Identifier: GPL-2.0-or-later

//! The audio device of the computer or phone.

use std::{
    error::Error,
    sync::{Arc, PoisonError, atomic::Ordering::Relaxed},
};

use cpal::{
    ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use nscript_audio::{Frame, SoundBank};

use crate::SoundPlayer;

/// The open device. The sound stops when this is dropped.
pub struct Stream(cpal::Stream);

impl Stream {
    /// The error is a device that is gone.
    pub fn play(&self) -> Result<(), Box<dyn Error>> {
        Ok(self.0.play()?)
    }

    pub fn pause(&self) -> Result<(), Box<dyn Error>> {
        Ok(self.0.pause()?)
    }
}

impl SoundPlayer {
    /// Plays on the device that is now the default one. Drop the old stream first.
    pub fn reopen(&self) -> Result<Stream, Box<dyn Error>> {
        let (device, format, mut config) = default_device()?;
        config.sample_rate = self.rate;
        self.is_lost.store(false, Relaxed);
        self.open(&device, format, config).map(Stream)
    }

    fn open(
        &self,
        device: &cpal::Device,
        format: SampleFormat,
        config: StreamConfig,
    ) -> Result<cpal::Stream, Box<dyn Error>> {
        let stream = match format {
            SampleFormat::F32 => self.open_stream::<f32>(device, config),
            SampleFormat::I16 => self.open_stream::<i16>(device, config),
            SampleFormat::I32 => self.open_stream::<i32>(device, config),
            SampleFormat::U16 => self.open_stream::<u16>(device, config),
            SampleFormat::U8 => self.open_stream::<u8>(device, config),
            other => Err(format!("unsupported audio format {other}").into()),
        }?;
        stream.play()?;
        Ok(stream)
    }

    fn open_stream<T: SizedSample + FromSample<f32>>(
        &self,
        device: &cpal::Device,
        config: StreamConfig,
    ) -> Result<cpal::Stream, Box<dyn Error>> {
        let mixer = Arc::clone(&self.mixer);
        let channels = usize::from(config.channels).max(1);
        let mut frames = Vec::<Frame>::new();
        let fill = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
            frames.resize(out.len() / channels, [0.0; 2]);
            mixer
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .render(&mut frames);
            for (out, &[left, right]) in out.chunks_exact_mut(channels).zip(&frames) {
                out.fill(T::EQUILIBRIUM);
                match out {
                    [one] => *one = T::from_sample((left + right) / 2.0),
                    [first, second, ..] => {
                        *first = T::from_sample(left);
                        *second = T::from_sample(right);
                    }
                    [] => {}
                }
            }
        };
        let is_lost = Arc::clone(&self.is_lost);
        let report = move |e: cpal::Error| {
            eprintln!("sound: {e}");
            if matches!(
                e.kind(),
                ErrorKind::DeviceNotAvailable
                    | ErrorKind::StreamInvalidated
                    | ErrorKind::BackendError
            ) {
                is_lost.store(true, Relaxed);
            }
        };
        Ok(device.build_output_stream(config, fill, report, None)?)
    }
}

/// Opens the default audio device. The sound stops when the stream is dropped.
pub fn open_device(bank: Option<SoundBank>) -> Result<(SoundPlayer, Stream), Box<dyn Error>> {
    let (device, format, config) = default_device()?;
    let player = SoundPlayer::new(config.sample_rate, bank);
    let stream = player.open(&device, format, config)?;
    Ok((player, Stream(stream)))
}

fn default_device() -> Result<(cpal::Device, SampleFormat, StreamConfig), Box<dyn Error>> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no audio device")?;
    let supported = device.default_output_config()?;
    let format = supported.sample_format();
    Ok((device, format, supported.into()))
}
