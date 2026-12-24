//! Flash video: tags one after another, each with its time.
use crate::{
    Time,
    mp4::{Movie, Sample, Track, number},
    own::{Framing, From, Heard, numbered},
    source::{Codec, Colour, PACKET, Picture, bad},
};
use std::{fs::File, io, os::unix::fs::FileExt};
use symphonia::core::{
    audio::Channels,
    codecs::audio::{AudioCodecParameters, well_known as id},
};

pub(crate) fn open(file: &File) -> io::Result<Movie> {
    let end = file.metadata()?.len();
    let mut head = [0; 9];
    file.read_exact_at(&mut head, 0)?;
    let mut at = number(&head[5..]) + 4;
    let (mut frames, mut config, mut codec) = (Vec::new(), None, None);
    let (mut sounds, mut sounding, mut first) = (Vec::new(), None, None);
    let mut tag = [0; 20];
    while at + 11 < end {
        let read = tag.len().min((end - at) as usize);
        tag[read..].fill(0);
        file.read_exact_at(&mut tag[..read], at)?;
        let (kind, size) = (tag[0] & 31, number(&tag[1..4]) as u32);
        let time = i64::from(number(&tag[4..7]) as u32 | u32::from(tag[7]) << 24);
        let place = at + 11;
        at = place + u64::from(size) + 4;
        if size as usize > PACKET || at > end + 4 {
            break;
        }
        // What follows the tag's own header of so many bytes.
        let rest = |before: u32| (place + u64::from(before), size.saturating_sub(before));
        match kind {
            9 => {
                let (first, what) = (tag[11], tag[12]);
                // The newer form names its codec in four letters.
                let (what, which, before, later) = if first & 0x80 != 0 {
                    let which = crate::avi::four(
                        &[tag[12], tag[13], tag[14], tag[15]]
                            .map(|letter| letter.to_ascii_uppercase()),
                    );
                    match first & 15 {
                        1 if matches!(which, Some(Codec::H264 | Codec::Hevc)) => (1, which, 8, 16),
                        1 | 3 => (1, which, 5, 0),
                        what => (what, which, 5, 0),
                    }
                } else {
                    match first & 15 {
                        7 => (what, Some(Codec::H264), 5, 13),
                        12 => (what, Some(Codec::Hevc), 5, 13),
                        _ => return Err(io::ErrorKind::Unsupported.into()),
                    }
                };
                let (offset, size) = rest(before);
                codec = codec.or(which);
                match what {
                    0 if config.is_none() => {
                        let mut bytes = vec![0; size.min(1 << 16) as usize];
                        file.read_exact_at(&mut bytes, offset)?;
                        config = Some(bytes);
                    }
                    1 if size > 0 => {
                        // Shown this much later than it's decoded.
                        let late = match later {
                            0 => 0,
                            at => (number(&tag[at..at + 3]) as i32) << 8 >> 8,
                        };
                        frames.push(Sample {
                            offset,
                            size,
                            at: (time + i64::from(late)) * 1_000_000,
                            key: first >> 4 & 7 == 1,
                        });
                    }
                    _ => {}
                }
            }
            8 => {
                let about = tag[11];
                first.get_or_insert(about);
                let aac = about >> 4 == 10;
                let (offset, size) = rest(if aac { 2 } else { 1 });
                if size == 0 {
                    continue;
                }
                if aac && tag[12] == 0 {
                    let mut bytes = vec![0; size.min(256) as usize];
                    file.read_exact_at(&mut bytes, offset)?;
                    sounding = Some(bytes);
                    continue;
                }
                sounds.push(Sample {
                    offset,
                    size,
                    at: time * 1_000_000,
                    key: true,
                });
            }
            _ => {}
        }
    }
    let codec = codec.ok_or(io::ErrorKind::Unsupported)?;
    let config = config.unwrap_or_default();
    let start = frames.iter().map(|frame| frame.at).min();
    let start = start.ok_or_else(|| bad("No picture"))?;
    for sample in frames.iter_mut().chain(&mut sounds) {
        sample.at -= start;
    }
    let mut times: Vec<Time> = frames.iter().map(|frame| frame.at).collect();
    times.sort_unstable();
    let last = times.last().copied().unwrap_or(0);
    let frame = (last / (times.len() as Time - 1).max(1)).max(1_000_000);
    let (width, height) = crate::stream::sized(codec, &config);
    let heard = first.and_then(|about| heard(about, sounding, sounds));
    Ok(Movie {
        picture: Picture {
            codec,
            width,
            height,
            config,
            colour: Colour::default(),
            turn: 0,
            frame,
            unordered: false,
        },
        length: last + frame,
        track: Track::new(frames)?,
        sounds: heard.into_iter().collect(),
    })
}

fn heard(first: u8, config: Option<Vec<u8>>, samples: Vec<Sample>) -> Option<Heard> {
    let rate = [5512, 11_025, 22_050, 44_100][usize::from(first >> 2 & 3)];
    let channels = u16::from(first & 1) + 1;
    let bits = if first & 2 == 0 { 8 } else { 16 };
    let mut about = AudioCodecParameters::new();
    let (codec, framing) = match first >> 4 {
        2 | 14 => numbered(0x55, 0)?,
        0 | 3 => numbered(1, bits)?,
        7 => numbered(6, 0)?,
        8 => numbered(7, 0)?,
        10 => {
            about.with_extra_data(config?.into());
            (id::CODEC_ID_AAC, Framing::Whole)
        }
        _ => return None,
    };
    about
        .for_codec(codec)
        .with_sample_rate(if first >> 4 == 14 { 8000 } else { rate })
        .with_channels(Channels::Discrete(channels));
    if framing == Framing::Whole {
        about.with_max_frames_per_packet(samples.iter().map(|s| u64::from(s.size)).max()?);
    }
    Some(Heard {
        about,
        framing,
        language: None,
        from: From::Samples(samples),
    })
}
