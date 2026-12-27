//! Bounded, unauthenticated cover downloads. Use one cache per radio task.
use std::{collections::VecDeque, io::Cursor, sync::Arc, time::Duration};

use image::{ImageReader, Limits};
use reqwest::{Client, Url};
use thiserror::Error;

const MAX_BYTES: usize = 4 * 1024 * 1024;
const CAPACITY: usize = 12;

#[derive(Debug, Error)]
pub enum ArtworkError {
    #[error("invalid radio cover URL")]
    Url,
    #[error("cover exceeds 4 MiB")]
    Size,
    #[error(transparent)]
    Http(#[from] reqwest::Error),
    #[error(transparent)]
    Decode(#[from] image::ImageError),
    #[error(transparent)]
    Worker(#[from] tokio::task::JoinError),
}

pub struct Artwork {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

fn decode(bytes: Vec<u8>) -> image::ImageResult<Artwork> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(2048);
    limits.max_image_height = Some(2048);
    limits.max_alloc = Some(32 * 1024 * 1024);
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    reader.limits(limits);
    let pixels = reader.decode()?.thumbnail(256, 256).into_rgba8();
    Ok(Artwork {
        size: [pixels.width() as usize, pixels.height() as usize],
        rgba: pixels.into_raw(),
    })
}

pub struct ArtworkCache {
    http: Client,
    entries: VecDeque<(Url, Arc<Artwork>)>,
}

impl ArtworkCache {
    pub fn new() -> reqwest::Result<Self> {
        Ok(Self {
            http: Client::builder()
                .timeout(Duration::from_secs(8))
                .redirect(reqwest::redirect::Policy::none())
                .build()?,
            entries: VecDeque::new(),
        })
    }

    pub async fn get(&mut self, src: &str) -> Result<Arc<Artwork>, ArtworkError> {
        let url = Url::parse(src).map_err(|_| ArtworkError::Url)?;
        if url.scheme() != "https"
            || !matches!(url.host_str(), Some("media.plaza.one" | "i.plaza.one"))
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
        {
            return Err(ArtworkError::Url);
        }
        if let Some(i) = self.entries.iter().position(|(key, _)| *key == url)
            && let Some(entry) = self.entries.remove(i)
        {
            let hit = entry.1.clone();
            self.entries.push_front(entry);
            return Ok(hit);
        }
        let mut response = self
            .http
            .get(url.clone())
            .send()
            .await?
            .error_for_status()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if chunk.len() > MAX_BYTES - bytes.len() {
                return Err(ArtworkError::Size);
            }
            bytes.extend_from_slice(&chunk);
        }
        let artwork = Arc::new(tokio::task::spawn_blocking(move || decode(bytes)).await??);
        self.entries.push_front((url, artwork.clone()));
        self.entries.truncate(CAPACITY);
        Ok(artwork)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_cover_decode() {
        let mut buf = Cursor::new(Vec::new());
        image::RgbaImage::new(512, 256)
            .write_to(&mut buf, image::ImageFormat::Png)
            .unwrap();
        let art = decode(buf.into_inner()).unwrap();
        assert_eq!(art.size, [256, 128]);
        assert_eq!(art.rgba.len(), 256 * 128 * 4);
        assert!(decode(vec![0; 16]).is_err());
    }

    #[tokio::test]
    async fn cache_hit_does_not_download_again() {
        let mut cache = ArtworkCache::new().unwrap();
        let url = "https://media.plaza.one/covers/image.jpg";
        let cover = Arc::new(Artwork {
            size: [1, 1],
            rgba: vec![0; 4],
        });
        cache
            .entries
            .push_back((Url::parse(url).unwrap(), cover.clone()));
        assert!(Arc::ptr_eq(&cache.get(url).await.unwrap(), &cover));
        assert!(matches!(
            cache.get("https://example.org/a.jpg").await,
            Err(ArtworkError::Url)
        ));
    }
}
