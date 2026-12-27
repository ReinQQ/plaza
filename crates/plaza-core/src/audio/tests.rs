use super::*;

fn snapshot() -> AudioSnapshot {
    AudioSnapshot {
        paused: false,
        state: PlaybackState::Stopped,
        source: Source::Hls,
        volume: 0.75,
        muted: false,
        low_quality: false,
        last_error: None,
    }
}

#[test]
fn gain_clamps_and_mute_preserves_the_slider() {
    let mut s = snapshot();
    s.apply(Command::SetVolume(-0.2));
    assert_eq!(s.gain(), 0.);
    s.apply(Command::SetVolume(9.));
    assert_eq!(s.gain(), 1.);
    s.apply(Command::SetMuted(true));
    s.apply(Command::SetVolume(0.25));
    assert_eq!(s.gain(), 0.);
    s.apply(Command::SetMuted(false));
    s.apply(Command::SetVolume(f32::NAN));
    assert_eq!(s.gain(), 0.25);
}

#[test]
fn commands_only_restart_when_needed() {
    let mut s = snapshot();
    assert_eq!(s.apply(Command::Play), Action::Restart);
    assert_eq!(s.state, PlaybackState::Buffering);
    assert_eq!(s.apply(Command::Play), Action::Continue);
    s.state = PlaybackState::Playing;
    assert_eq!(s.apply(Command::SetSource(Source::Mp3)), Action::Restart);
    assert_eq!(s.source, Source::Mp3);
    assert_eq!(s.apply(Command::SetSource(Source::Mp3)), Action::Continue);
    assert_eq!(s.apply(Command::SetLowQuality(true)), Action::Restart);
    assert_eq!(s.state, PlaybackState::Buffering);
    assert_eq!(s.apply(Command::SetLowQuality(true)), Action::Continue);
    assert_eq!(s.apply(Command::Pause), Action::Idle);
    assert_eq!(s.state, PlaybackState::Stopped);
    assert_eq!(s.apply(Command::SetLowQuality(false)), Action::Continue);
    s.state = PlaybackState::Error("unplugged".into());
    assert_eq!(s.apply(Command::Play), Action::Restart);
    s.state = PlaybackState::Reconnecting;
    assert_eq!(s.apply(Command::Stop), Action::Idle);
    assert_eq!(s.state, PlaybackState::Stopped);
    assert_eq!(s.apply(Command::Shutdown), Action::Exit);
}

#[tokio::test(start_paused = true)]
async fn backoff_is_capped_and_commands_interrupt_the_wait() {
    assert_eq!(
        [0, 1, 2, 3, 4, 5, u32::MAX].map(|n| backoff(n).as_secs()),
        [1, 2, 4, 8, 16, 30, 30]
    );
    let (tx, rx) = mpsc::channel(4);
    let mut actor = Actor {
        notify: watch::channel(()).0,
        client: network::client().unwrap(),
        rx,
        current: snapshot(),
        shared: Arc::new(ArcSwap::from_pointee(snapshot())),
    };
    actor.current.state = PlaybackState::Reconnecting;
    let before = Instant::now();
    tx.send(Command::SetMuted(true)).await.unwrap();
    assert_eq!(actor.wait_to_retry(backoff(2)).await, Action::Continue);
    assert_eq!(before.elapsed(), Duration::from_secs(4));
    let retained = actor.shared.load_full();
    tx.send(Command::SetVolume(0.125)).await.unwrap();
    tx.send(Command::Stop).await.unwrap();
    assert_eq!(actor.wait_to_retry(backoff(5)).await, Action::Idle);
    assert_eq!(before.elapsed(), Duration::from_secs(4));
    let current = actor.shared.load_full();
    assert_eq!(
        (&retained.state, retained.volume, retained.muted),
        (&PlaybackState::Reconnecting, 0.75, true)
    );
    assert_eq!(
        (&current.state, current.volume, current.muted),
        (&PlaybackState::Stopped, 0.125, true)
    );
}

#[tokio::test]
async fn cancelled_loader_unblocks_the_decoder_without_network_or_device() {
    let (cancel, stop) = watch::channel(());
    let (tx, chunks) = mpsc::channel(1);
    let shared = Arc::new(ArcSwap::from_pointee(snapshot()));
    let signal = stop.clone();
    let worker =
        tokio::task::spawn_blocking(move || decode::run(chunks, signal, shared, Arc::default()));
    drop(cancel);
    network::run(network::client().unwrap(), Source::Mp3, false, tx, stop)
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_secs(2), worker)
            .await
            .unwrap()
            .unwrap()
            .is_err()
    );
}

#[tokio::test]
async fn dropped_connection_retries_and_shutdown_cancels_stalled_request() {
    // Keep requests on loopback. Drop the first connection and leave the
    // second one open without sending any headers.
    let server = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy = reqwest::Proxy::all(format!("http://{}", server.local_addr().unwrap())).unwrap();
    let (tx, rx) = mpsc::channel(4);
    let shared = Arc::new(ArcSwap::from_pointee(snapshot()));
    let actor = Actor {
        notify: watch::channel(()).0,
        client: reqwest::Client::builder().proxy(proxy).build().unwrap(),
        rx,
        current: snapshot(),
        shared: shared.clone(),
    };
    let task = tokio::spawn(actor.run());
    tokio::time::timeout(Duration::from_secs(6), async {
        tx.send(Command::Play).await.unwrap();
        let (connection, _) = server.accept().await.unwrap();
        let disconnected = Instant::now();
        drop(connection);
        while shared.load().state != PlaybackState::Reconnecting {
            sleep(Duration::from_millis(10)).await;
        }
        let retry = shared.load_full();
        assert!(retry.last_error.is_some());
        let (_pending, _) = server.accept().await.unwrap();
        assert!(disconnected.elapsed() >= Duration::from_secs(1));
        assert_eq!(shared.load().state, PlaybackState::Buffering);
        tx.send(Command::Shutdown).await.unwrap();
        task.await.unwrap();
        assert_eq!(shared.load().state, PlaybackState::Stopped);
        assert_eq!(retry.state, PlaybackState::Reconnecting);
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn playback_notifications_follow_publication_and_stop_on_shutdown() {
    let engine = AudioEngine::new().unwrap();
    let mut changes = engine.changes();
    let old = engine.snapshot();
    engine.send(Command::SetMuted(true)).await.unwrap();
    changes.changed().await.unwrap();
    assert!(!old.muted);
    assert!(engine.snapshot().muted);
    engine.shutdown().await.unwrap();
    changes.changed().await.unwrap();
    assert!(changes.changed().await.is_err());
}

#[tokio::test]
async fn bounded_commands_and_orderly_shutdown() {
    let settings = Settings {
        use_hls: false,
        volume: 32,
        ..Settings::default()
    };
    let engine = AudioEngine::from_settings(&settings).unwrap();
    let old = engine.snapshot();
    assert_eq!((old.source, old.volume), (Source::Mp3, 0.32));
    for _ in 0..32 {
        engine.try_send(Command::SetMuted(true)).unwrap();
    }
    assert!(matches!(
        engine.try_send(Command::Stop),
        Err(mpsc::error::TrySendError::Full(_))
    ));
    let shared = engine.shared.clone();
    engine.shutdown().await.unwrap();
    let final_state = shared.load_full();
    assert_eq!(final_state.state, PlaybackState::Stopped);
    assert!(final_state.muted);
    assert!(!old.muted);
}
#[test]
fn toggle_distinguishes_pause_and_hardware_stop() {
    let mut state = snapshot();
    assert_eq!(state.apply(Command::Toggle), Action::Restart);
    assert_eq!(state.apply(Command::Toggle), Action::Idle);
    assert!(state.paused);
    assert_eq!(state.apply(Command::Toggle), Action::Restart);
    assert!(!state.paused);
    assert_eq!(state.apply(Command::Stop), Action::Idle);
    assert!(!state.paused);
}
