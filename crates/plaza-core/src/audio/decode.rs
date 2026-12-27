use std::{
    io::{self, Cursor, Read},
    sync::{Arc, atomic::Ordering},
};

use symphonia::core::{
    codecs::registry::CodecRegistry,
    common::{Limit, Tier},
    errors::Error,
    formats::{TrackType, probe::Hint},
    io::{MediaSourceStream, ReadOnlySource},
    meta::MetadataOptions,
};
use tokio::sync::{mpsc, watch};

use super::{
    Result, Shared,
    output::{Activity, Output},
};

struct StreamReader {
    chunks: mpsc::Receiver<Vec<u8>>,
    current: Cursor<Vec<u8>>,
    stop: watch::Receiver<()>,
}

impl Read for StreamReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while !buf.is_empty() && self.stop.has_changed().is_ok() {
            let count = self.current.read(buf)?;
            if count > 0 {
                return Ok(count);
            }
            // Dropping the loader closes this channel even on cancellation.
            let Some(bytes) = self.chunks.blocking_recv() else {
                break;
            };
            self.current = Cursor::new(bytes);
        }
        Ok(0)
    }
}

/// Runs entirely on the blocking pool, including device creation and teardown.
pub(super) fn run(
    chunks: mpsc::Receiver<Vec<u8>>,
    stop: watch::Receiver<()>,
    state: Shared,
    activity: Arc<Activity>,
) -> Result<()> {
    let source = StreamReader {
        chunks,
        current: Cursor::default(),
        stop: stop.clone(),
    };
    let stream = MediaSourceStream::new(Box::new(ReadOnlySource::new(source)), Default::default());
    let metadata = MetadataOptions::default()
        .limit_tag_bytes(Limit::Maximum(4096))
        .limit_visual_bytes(Limit::Maximum(0));
    let mut format = symphonia::default::get_probe().probe(
        &Hint::new(),
        stream,
        Default::default(),
        metadata,
    )?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or("no audio track")?;
    let id = track.id;
    let params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or("missing codec parameters")?;
    let mut codecs = CodecRegistry::new();
    symphonia::default::register_enabled_codecs(&mut codecs);
    codecs.register_audio_decoder_at_tier::<symphonia_opus::OpusDecoder>(Tier::Fallback);
    let mut decoder = codecs.make_audio_decoder(params, &Default::default())?;

    let mut output = None;
    let mut samples = Vec::<f32>::new();
    let mut bad_frames = 0;
    while stop.has_changed().is_ok() {
        let Some(packet) = format.next_packet()? else {
            break;
        };
        if packet.track_id != id {
            continue;
        }
        let audio = match decoder.decode(&packet) {
            Ok(audio) => audio,
            Err(Error::DecodeError(_)) if bad_frames < 16 => {
                bad_frames += 1;
                continue;
            }
            Err(error) => return Err(error.into()),
        };
        bad_frames = 0;
        let rate = audio.spec().rate();
        let channels = audio.spec().channels().count();
        if !(8000..=192000).contains(&rate)
            || !(1..=2).contains(&channels)
            || audio.samples_interleaved() > 32768
        {
            return Err("unsupported decoded audio format".into());
        }
        if output.is_none() {
            output = Some(
                Output::open(state.clone(), activity.clone()).inspect_err(|_| {
                    activity.failed.store(true, Ordering::Relaxed);
                })?,
            );
        }
        samples.resize(audio.samples_interleaved(), 0.);
        audio.copy_to_slice_interleaved(&mut samples);
        if let Some(output) = &mut output {
            output.write(&samples, channels, rate, &stop);
        }
    }
    Ok(())
}
