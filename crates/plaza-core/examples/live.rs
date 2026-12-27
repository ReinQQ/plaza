//! Run with `cargo run -p plaza-core --example live -- [hls|mp3|ogg] [--low]`.
//! Requires network access and a default output device. Uses 15% application gain.
use std::{env, time::Duration};

use plaza_core::{
    audio::{AudioEngine, Command, PlaybackState, Source},
    config::Settings,
};
use tokio::time::{Instant, sleep, timeout};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut source = Source::Hls;
    let mut settings = Settings {
        volume: 15,
        ..Settings::default()
    };
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "hls" => source = Source::Hls,
            "mp3" => source = Source::Mp3,
            "ogg" => source = Source::Ogg,
            "--low" => settings.low_quality = true,
            _ => return Err("usage: live [hls|mp3|ogg] [--low]".into()),
        }
    }
    let engine = AudioEngine::with_source(source, &settings)?;
    engine.send(Command::Play).await?;
    let result = timeout(Duration::from_secs(45), async {
        let mut previous = None;
        let mut started = None;
        loop {
            let frame = engine.snapshot();
            if previous.as_ref() != Some(&frame.state) {
                println!(
                    "{source:?}: {:?} {}",
                    frame.state,
                    frame.last_error.as_deref().unwrap_or("")
                );
                previous = Some(frame.state.clone());
            }
            match &frame.state {
                PlaybackState::Playing => {
                    if started.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(5)
                    {
                        return Ok(());
                    }
                }
                PlaybackState::Error(message) => return Err(message.clone()),
                _ => started = None,
            }
            sleep(Duration::from_millis(100)).await;
        }
    })
    .await;
    engine.shutdown().await?;
    result.map_err(|_| "timed out waiting for five seconds of playback")??;
    println!("5 seconds played, audio device released.");
    Ok(())
}
