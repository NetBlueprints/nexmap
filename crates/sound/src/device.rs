//! The real audio device.

use crate::mixer::{Link, Mixer, Shared};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

/// An open device. Dropping `_stream` lets go of it.
pub(crate) struct Opened {
    pub rate: u32,
    pub link: Link,
    pub _stream: Box<dyn std::any::Any>,
}

/// Opens the default output, or returns nothing if there is none to be had.
pub(crate) fn open(shared: &Arc<Shared>) -> Option<Opened> {
    #[cfg(target_os = "linux")]
    let said = alsa::Output::local_error_handler().ok();
    let opened = open_default(shared);
    #[cfg(target_os = "linux")]
    if opened.is_none()
        && let Some(said) = said
    {
        said.borrow().buffer_string(say_once);
    }
    opened
}

/// Without a sound card every sound fails the same way. The terminal hears of the first.
#[cfg(target_os = "linux")]
fn say_once(why: &[u8]) {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        let why = String::from_utf8_lossy(why);
        match why.lines().next().map(str::trim).filter(|line| !line.is_empty()) {
            Some(why) => eprintln!("nexmap: there is no sound. {why}"),
            None => eprintln!("nexmap: there is no sound."),
        }
    });
}

fn open_default(shared: &Arc<Shared>) -> Option<Opened> {
    let device = cpal::default_host().default_output_device()?;
    let supported = device.default_output_config().ok()?;
    let format = supported.sample_format();
    let mut config: StreamConfig = supported.into();
    // Ten milliseconds keeps a click with its button. Some drivers refuse a fixed size.
    config.buffer_size = BufferSize::Fixed(config.sample_rate / 100);
    start(&device, format, config, shared).or_else(|| {
        config.buffer_size = BufferSize::Default;
        start(&device, format, config, shared)
    })
}

fn start(
    device: &cpal::Device,
    format: SampleFormat,
    config: StreamConfig,
    shared: &Arc<Shared>,
) -> Option<Opened> {
    match format {
        SampleFormat::F32 => start_as::<f32>(device, config, shared),
        SampleFormat::F64 => start_as::<f64>(device, config, shared),
        SampleFormat::I8 => start_as::<i8>(device, config, shared),
        SampleFormat::I16 => start_as::<i16>(device, config, shared),
        SampleFormat::I24 => start_as::<cpal::I24>(device, config, shared),
        SampleFormat::I32 => start_as::<i32>(device, config, shared),
        SampleFormat::U8 => start_as::<u8>(device, config, shared),
        SampleFormat::U16 => start_as::<u16>(device, config, shared),
        SampleFormat::U32 => start_as::<u32>(device, config, shared),
        _ => None,
    }
}

fn start_as<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    shared: &Arc<Shared>,
) -> Option<Opened> {
    let (mut mixer, link) = Mixer::new(shared.clone(), config.sample_rate);
    let channels = usize::from(config.channels);
    let on_error = {
        let shared = shared.clone();
        move |error: cpal::Error| {
            // These three are only notices; the stream carries on.
            let notice = matches!(
                error.kind(),
                ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied
            );
            if !notice {
                shared.failed.store(true, Relaxed);
            }
        }
    };
    let stream = device
        .build_output_stream(
            config,
            move |block: &mut [T], _: &_| mixer.fill(block, channels),
            on_error,
            Some(Duration::from_secs(1)),
        )
        .ok()?;
    stream.play().ok()?;
    Some(Opened { rate: config.sample_rate, link, _stream: Box::new(stream) })
}
