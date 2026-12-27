//! The station serves HLS v3: a variant list followed by live MPEG-TS segments.
use std::io::{self, BufRead, Read};

use reqwest::Url;

pub(super) const MAX_PLAYLIST: usize = 64 * 1024;
const MAX_LINE: usize = 2048;
const MAX_ENTRIES: usize = 128;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

// LF is the delimiter, CR counts against the byte budget. On error the caller
// discards the entire playlist, including the unread tail of the record.
fn record(reader: &mut impl BufRead, buf: &mut Vec<u8>) -> io::Result<bool> {
    buf.clear();
    let n = reader.take((MAX_LINE + 1) as u64).read_until(b'\n', buf)?;
    if buf.last() == Some(&b'\n') {
        buf.pop();
    }
    if buf.len() > MAX_LINE {
        return Err(invalid("HLS line too long"));
    }
    Ok(n != 0)
}

pub(super) enum Playlist {
    Master(Vec<(u32, Url)>),
    Media { sequence: u64, segments: Vec<Url> },
}

impl Playlist {
    pub(super) fn variant(self, low: bool) -> io::Result<Url> {
        let Self::Master(variants) = self else {
            return Err(invalid("expected master playlist"));
        };
        variants
            .into_iter()
            .min_by_key(|(rate, _)| if low { *rate } else { u32::MAX - rate })
            .map(|(_, url)| url)
            .ok_or_else(|| invalid("missing HLS variant"))
    }
}

pub(super) fn parse(base: &Url, mut bytes: &[u8]) -> io::Result<Playlist> {
    if bytes.len() > MAX_PLAYLIST {
        return Err(invalid("playlist too large"));
    }
    let mut line = Vec::with_capacity(MAX_LINE + 1);
    if !record(&mut bytes, &mut line)? || !matches!(line.as_slice(), b"#EXTM3U" | b"#EXTM3U\r") {
        return Err(invalid("missing EXTM3U"));
    }
    let mut sequence = 0;
    let mut variants = Vec::new();
    let mut segments = Vec::new();
    let mut bandwidth = None;
    while record(&mut bytes, &mut line)? {
        let s = std::str::from_utf8(&line)
            .map_err(|_| invalid("invalid playlist UTF-8"))?
            .trim();
        if let Some(attrs) = s.strip_prefix("#EXT-X-STREAM-INF:") {
            let rate = attrs
                .split(',')
                .find_map(|s| s.trim().strip_prefix("BANDWIDTH="))
                .and_then(|v| v.parse::<u32>().ok())
                .filter(|v| *v > 0)
                .ok_or_else(|| invalid("invalid HLS bandwidth"))?;
            if bandwidth.replace(rate).is_some() {
                return Err(invalid("missing HLS variant URI"));
            }
        } else if let Some(n) = s.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            sequence = n.parse().map_err(|_| invalid("invalid media sequence"))?;
        } else if s.starts_with("#EXT-X-KEY:") || s.starts_with("#EXT-X-BYTERANGE:") {
            return Err(invalid("unsupported HLS encryption or byte range"));
        } else if !s.is_empty() && !s.starts_with('#') {
            if variants.len() + segments.len() >= MAX_ENTRIES {
                return Err(invalid("too many HLS entries"));
            }
            let url = base.join(s).map_err(|_| invalid("invalid HLS URI"))?;
            if url.origin() != base.origin()
                || !url.username().is_empty()
                || url.password().is_some()
            {
                return Err(invalid("unexpected HLS origin"));
            }
            if let Some(rate) = bandwidth.take() {
                variants.push((rate, url));
            } else {
                segments.push(url);
            }
        }
    }
    match (variants.is_empty(), segments.is_empty(), bandwidth) {
        (false, true, None) => Ok(Playlist::Master(variants)),
        (true, false, None) => Ok(Playlist::Media { sequence, segments }),
        _ => Err(invalid("empty or inconsistent HLS playlist")),
    }
}

/// Extract the station's single audio PES stream. Ignore PAT, PMT and timed
/// ID3. Detect the audio PID from the PES stream id instead of hard-coding it.
pub(super) fn adts(segment: &[u8]) -> io::Result<Vec<u8>> {
    const TS: usize = 188;
    let (packets, tail) = segment.as_chunks::<TS>();
    if !tail.is_empty() {
        return Err(invalid("truncated TS segment"));
    }
    let mut audio = Vec::with_capacity(segment.len());
    let mut audio_pid = None;
    let mut remaining = 0;
    for packet in packets {
        if packet[0] != 0x47 || packet[1] & 0x80 != 0 {
            return Err(invalid("invalid TS sync or transport error"));
        }
        if packet[3] & 0x10 == 0 {
            continue;
        }
        let pid = u16::from_be_bytes([packet[1] & 0x1f, packet[2]]);
        let offset = if packet[3] & 0x20 != 0 {
            5 + packet[4] as usize
        } else {
            4
        };
        let mut data = packet
            .get(offset..)
            .ok_or_else(|| invalid("invalid TS adaptation field"))?;
        if packet[1] & 0x40 != 0 {
            if !matches!(data, [0, 0, 1, 0xc0..=0xdf, ..]) {
                continue;
            }
            if data.len() < 9 || remaining != 0 {
                return Err(invalid("truncated audio PES"));
            }
            audio_pid = Some(pid);
            let len = u16::from_be_bytes([data[4], data[5]]) as usize;
            let header_len = 3 + data[8] as usize;
            remaining = len
                .checked_sub(header_len)
                .ok_or_else(|| invalid("invalid audio PES length"))?;
            data = data
                .get(6 + header_len..)
                .ok_or_else(|| invalid("invalid audio PES header"))?;
        }
        if Some(pid) == audio_pid {
            let size = remaining.min(data.len());
            audio.extend_from_slice(&data[..size]);
            remaining -= size;
        }
    }
    if remaining != 0 || !matches!(audio.as_slice(), [0xff, b, ..] if b & 0xf6 == 0xf0) {
        return Err(invalid("missing or incomplete AAC data"));
    }
    Ok(audio)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn bounded_records_include_final_line_and_reject_before_accumulation() {
        let mut buf = Vec::new();
        let mut data = vec![b'a'; MAX_LINE];
        data.extend_from_slice(b"\n\nb\r\nend");
        let mut reader = Cursor::new(data);
        for expected in [MAX_LINE, 0, 2, 3] {
            assert!(record(&mut reader, &mut buf).unwrap());
            assert_eq!(buf.len(), expected);
        }
        assert!(!record(&mut reader, &mut buf).unwrap());
        for len in [MAX_LINE + 1, 32 * 1024] {
            let mut reader = Cursor::new(vec![b'x'; len]);
            assert!(record(&mut reader, &mut buf).is_err());
            assert_eq!(reader.position() as usize, MAX_LINE + 1);
            assert_eq!(buf.len(), MAX_LINE + 1);
        }
        assert!(record(&mut &vec![b'a'; MAX_LINE][..], &mut buf).unwrap());
    }

    #[test]
    fn bandwidth_selection_and_live_sequence() {
        let base = Url::parse("https://radio.plaza.one/hls").unwrap();
        let master = b"#EXTM3U\r\n#EXT-X-STREAM-INF:BANDWIDTH=140800,CODECS=\"mp4a.40.2\"\r\nhi.m3u8\r\n#EXT-X-STREAM-INF:BANDWIDTH=70400\nlo.m3u8";
        for (low, path) in [(true, "/lo.m3u8"), (false, "/hi.m3u8")] {
            assert_eq!(
                parse(&base, master).unwrap().variant(low).unwrap().path(),
                path
            );
        }
        let Playlist::Media { sequence, segments } = parse(
            &base,
            b"#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:91\n#EXTINF:2,\na.ts\nb.ts",
        )
        .unwrap() else {
            panic!()
        };
        assert_eq!(sequence, 91);
        assert_eq!(segments[1].as_str(), "https://radio.plaza.one/b.ts");
        assert!(parse(&base, b"#EXTM3U\n//other.example/track.ts").is_err());
        assert!(parse(&base, b"#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=7").is_err());
        assert!(parse(&base, &vec![0; MAX_PLAYLIST + 1]).is_err());
    }

    #[test]
    fn audio_pes_can_span_packets_with_other_pids_in_between() {
        let mut ts = [0xff; 188 * 3];
        ts[..16].copy_from_slice(&[
            0x47, 0x41, 0, 0x10, 0, 0, 1, 0xc0, 0, 180, 0x80, 0, 0, 0xff, 0xf1, 1,
        ]);
        ts[188..196].copy_from_slice(&[0x47, 0x41, 1, 0x10, 0, 0, 1, 0xbd]);
        ts[376..382].copy_from_slice(&[0x47, 1, 0, 0x11, 2, 3]);
        assert!(adts(&ts[..188]).is_err());
        let frames = adts(&ts).unwrap();
        assert_eq!(frames.len(), 177);
        assert_eq!(&frames[175..], &[2, 3]);
        ts[3] |= 0x20;
        ts[4] = 255;
        assert!(adts(&ts).is_err());
    }
}
