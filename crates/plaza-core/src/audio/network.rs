use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::{Client, Response, Url};
use tokio::{
    sync::{mpsc, watch},
    time::{Instant, sleep, timeout},
};

use super::{
    Result, Source,
    hls::{self, Playlist},
};

const RADIO: &str = "https://radio.plaza.one/";
const TIMEOUT: Duration = Duration::from_secs(12);
const MAX_SEGMENT: usize = 512 * 1024;
const CHUNK: usize = 8192;

pub(super) fn client() -> reqwest::Result<Client> {
    Client::builder()
        .user_agent("NightwavePlazaDesktop/1.0")
        .redirect(reqwest::redirect::Policy::none())
        .http1_max_headers(64)
        .connect_timeout(Duration::from_secs(6))
        .read_timeout(TIMEOUT)
        .build()
}

async fn open(client: &Client, url: &Url) -> Result<Response> {
    let response = timeout(TIMEOUT, client.get(url.clone()).send()).await??;
    if !response.status().is_success() {
        return Err(format!("radio returned HTTP {}", response.status()).into());
    }
    // reqwest handles HTTP framing. Reject oversized header fields before use.
    if response
        .headers()
        .iter()
        .any(|(name, value)| name.as_str().len() + value.len() > 4096)
    {
        return Err("radio header too long".into());
    }
    Ok(response)
}

async fn fetch(client: &Client, url: &Url, limit: usize) -> Result<Vec<u8>> {
    timeout(TIMEOUT, async {
        let mut response = open(client, url).await?;
        if response
            .content_length()
            .is_some_and(|len| len > limit as u64)
        {
            return Err("HLS content length exceeds limit".into());
        }
        let mut bytes = Vec::new();
        while let Some(part) = response.chunk().await? {
            if part.len() > limit - bytes.len() {
                return Err("HLS body exceeds limit".into());
            }
            bytes.extend_from_slice(&part);
        }
        Ok(bytes)
    })
    .await?
}

async fn send(tx: &mpsc::Sender<Vec<u8>>, bytes: &[u8]) -> Result<()> {
    for chunk in bytes.chunks(CHUNK) {
        tx.send(chunk.to_vec()).await?;
    }
    Ok(())
}

async fn playlist(client: &Client, url: &Url) -> Result<Playlist> {
    let bytes = fetch(client, url, hls::MAX_PLAYLIST).await?;
    Ok(hls::parse(url, &bytes)?)
}

async fn hls_stream(
    client: &Client,
    master: Url,
    low: bool,
    tx: &mpsc::Sender<Vec<u8>>,
) -> Result<()> {
    let media = playlist(client, &master).await?.variant(low)?;
    let mut next = None;
    let mut last_segment = Instant::now();
    loop {
        let Playlist::Media { sequence, segments } = playlist(client, &media).await? else {
            return Err("expected media playlist".into());
        };
        // Start near the live edge. Each refresh overlaps the previous window.
        let end = sequence
            .checked_add(segments.len() as u64)
            .ok_or("media sequence overflow")?;
        let cursor = next.get_or_insert(end.saturating_sub(3).max(sequence));
        if *cursor < sequence || *cursor > end {
            return Err("HLS live window moved past playback".into());
        }
        for uri in segments.iter().skip((*cursor - sequence) as usize) {
            let segment = fetch(client, uri, MAX_SEGMENT).await?;
            send(tx, &hls::adts(&segment)?).await?;
            *cursor += 1;
            last_segment = Instant::now();
        }
        if last_segment.elapsed() > TIMEOUT {
            return Err("stalled HLS playlist".into());
        }
        sleep(Duration::from_secs(1)).await;
    }
}

fn endpoint(source: Source, low: bool) -> Result<Url> {
    let path = match (source, low) {
        (Source::Hls, _) => "hls",
        (Source::Mp3, false) => "mp3",
        (Source::Mp3, true) => "mp3_low",
        (Source::Ogg, _) => "ogg",
    };
    let mut url = Url::parse(RADIO)?.join(path)?;
    if source == Source::Mp3 {
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
        url.query_pairs_mut()
            .append_pair("nocache", &now.to_string());
    }
    Ok(url)
}

async fn download(
    client: Client,
    source: Source,
    low: bool,
    tx: mpsc::Sender<Vec<u8>>,
) -> Result<()> {
    let url = endpoint(source, low)?;
    if source == Source::Hls {
        return hls_stream(&client, url, low, &tx).await;
    }
    let mut response = open(&client, &url).await?;
    while let Some(bytes) = response.chunk().await? {
        send(&tx, &bytes).await?;
    }
    Err("radio closed the stream".into())
}

pub(super) async fn run(
    client: Client,
    source: Source,
    low: bool,
    tx: mpsc::Sender<Vec<u8>>,
    mut stop: watch::Receiver<()>,
) -> Result<()> {
    // Sender drop also cancels DNS, request body reads, playlist sleeps and full queues.
    tokio::select! {
        biased;
        _ = stop.changed() => Ok(()),
        result = download(client, source, low, tx) => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[test]
    fn direct_stream_urls() {
        assert_eq!(endpoint(Source::Mp3, true).unwrap().path(), "/mp3_low");
        assert!(
            endpoint(Source::Mp3, false)
                .unwrap()
                .as_str()
                .starts_with("https://radio.plaza.one/mp3?nocache=")
        );
        assert_eq!(endpoint(Source::Ogg, false).unwrap().path(), "/ogg");
    }

    #[tokio::test]
    async fn chunked_body_cannot_exceed_budget() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let serve = async {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0; 4096];
            let mut used = 0;
            while !request[..used].ends_with(b"\r\n\r\n") {
                let n = socket.read(&mut request[used..]).await.unwrap();
                assert!(n > 0);
                used += n;
            }
            socket.write_all(b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n4\r\n1234\r\n1\r\n5\r\n0\r\n\r\n").await.unwrap();
        };
        let client = client().unwrap();
        let (_, result) = tokio::join!(serve, fetch(&client, &url, 4));
        assert_eq!(result.unwrap_err().to_string(), "HLS body exceeds limit");
    }
}
