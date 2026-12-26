//! A file's sound: decoded, sped up or slowed, and played through the
//! desktop's sound server (PipeWire, or PulseAudio), whose clock a video's
//! pictures are shown by.
//!
//! Playing from one place at one speed is a [`Run`], with a stream of its own
//! to the server. A moment of sound is known by how many came before it in
//! that stream, so what's heard now is counted, not guessed.
use crate::{
    Time, avi, flv, mp4,
    own::Own,
    pulse,
    source::{Container, Place, container},
    stream,
    stretch::{Pair, Stretch},
};
use oxideav_dts::{CoreStreamDecoder, parse_frame_header};
use rusty_aac::AacDecoder;
use rusty_opus::multistream::{ChannelLayout, OpusMSDecoder};
use std::{
    collections::VecDeque,
    fs::File,
    io,
    sync::{
        Arc, Condvar, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{Receiver, Sender, TryRecvError, channel},
    },
    time::{Duration, Instant},
};
use symphonia::core::{
    audio::{Channels, Position},
    codecs::audio::{AudioDecoder, AudioDecoderOptions, well_known as id},
    formats::{FormatReader, SeekMode, SeekTo, TrackType, probe::Hint},
    io::{MediaSource, MediaSourceStream},
    packet::Packet,
};

/// Sound decoded ahead of what's playing, in seconds.
const AHEAD: f64 = 0.4;
/// What the server keeps, in seconds: small enough to stop at once.
const SERVER: f64 = 0.12;
/// The most the server takes at a time, in moments.
const BLOCK: u64 = 8192;
/// Longer than it takes to play one, and to be heard.
const STOPPED: Duration = Duration::from_millis(250);

/// Whether all `had` moments of a sound have been heard: the server's taken
/// `read` of them, plays them `late` moments after, and has had no more for
/// `still` since.
///
/// PipeWire takes whole blocks, and never says it's had the part of one that a
/// sound ends with: it's over once the last whole one is.
fn is_over(had: u64, read: u64, late: f64, still: Duration) -> bool {
    // Speakers that were asleep take a while to begin.
    let quiet = if read > 0 { STOPPED } else { 16 * STOPPED };
    read as f64 - late >= had as f64 - 1. || had.saturating_sub(read) < BLOCK && still > quiet
}

/// A track of sound, to choose by its language.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub language: Option<String>,
    id: u32,
}

/// What a song says it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Song {
    pub title: Option<String>,
    pub artist: Option<String>,
}

/// Plays a file's sound. Dropped, it stops.
pub struct Sound {
    pub song: Song,
    pub tracks: Vec<Track>,
    /// How long it is, where the file says.
    pub length: Option<Time>,
    asks: Sender<Ask>,
    now: Arc<Now>,
    muted: Arc<AtomicBool>,
}
enum Ask {
    Play { from: Time, speed: f64, ask: u64 },
    Pause,
    Track(u32),
}

/// What's heard, for whoever keeps time by it.
#[derive(Default)]
struct Now(Mutex<Heard>);
#[derive(Clone, Copy, Default)]
struct Heard {
    /// Which ask it answers: an older one's time is no use.
    ask: u64,
    /// The time in the file heard at a moment, and how fast it goes.
    at: Option<(Time, Instant, f64)>,
    ended: bool,
}
impl Now {
    /// Something else is asked: nothing's heard until that is.
    fn next(&self) -> u64 {
        let mut now = lock(&self.0);
        *now = Heard {
            ask: now.ask + 1,
            ..Default::default()
        };
        now.ask
    }
    fn set(&self, heard: Heard) {
        let mut now = lock(&self.0);
        if now.ask == heard.ask {
            *now = heard;
        }
    }
}
/// A panic elsewhere leaves plain numbers behind, good to go on with.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|broken| broken.into_inner())
}

impl Sound {
    /// Reads what sound `file` has; none it can decode is an error.
    pub fn open(file: Arc<File>) -> io::Result<Self> {
        let reader = Reader::open(file)?;
        let (tracks, length) = (reader.tracks.clone(), reader.length);
        let song = reader.song.clone();
        let (asks, asked) = channel();
        let (now, muted) = (Arc::<Now>::default(), Arc::<AtomicBool>::default());
        let shared = (now.clone(), muted.clone());
        std::thread::Builder::new()
            .name("sound".into())
            .spawn(move || play(reader, &asked, &shared.0, &shared.1))?;
        Ok(Sound {
            song,
            tracks,
            length,
            asks,
            now,
            muted,
        })
    }
    /// Plays from a time, at a speed.
    pub fn play(&self, from: Time, speed: f64) {
        let ask = self.now.next();
        // Refused, its thread has gone, and there's no sound to be had.
        let _ = self.asks.send(Ask::Play { from, speed, ask });
    }
    pub fn pause(&self) {
        self.now.next();
        let _ = self.asks.send(Ask::Pause);
    }
    /// Another track, from the next [`Self::play`] on.
    pub fn choose(&self, track: &Track) {
        let _ = self.asks.send(Ask::Track(track.id));
    }
    pub fn mute(&self, muted: bool) {
        self.muted.store(muted, Relaxed);
    }
    /// The time in the file heard now. None before the first sound comes out.
    pub fn now(&self) -> Option<Time> {
        let (at, when, speed) = lock(&self.now.0).at?;
        Some(at + (when.elapsed().as_nanos() as f64 * speed) as Time)
    }
    /// All of it's been heard.
    pub fn ended(&self) -> bool {
        lock(&self.now.0).ended
    }
}

/// The sound's thread: does as asked, and keeps a run fed.
fn play(mut reader: Reader, asked: &Receiver<Ask>, now: &Now, muted: &Arc<AtomicBool>) {
    let mut server = None;
    let mut run: Option<Run> = None;
    loop {
        let ask = match &run {
            None => asked.recv().map_err(|_| TryRecvError::Disconnected),
            Some(_) => asked.try_recv(),
        };
        match ask {
            Ok(Ask::Play { from, speed, ask }) => {
                drop(run.take());
                // The one there was may have been restarted since.
                if server.as_ref().is_none_or(pulse::Server::gone) {
                    server = pulse::Server::connect("Jellyfiche").ok();
                }
                run = server.as_ref().and_then(|server| {
                    reader.seek(from)?;
                    Run::start(server, reader.rate, (from, speed, ask), muted.clone())
                });
                if run.is_none() {
                    server = None;
                }
            }
            Ok(Ask::Pause) => run = None,
            Ok(Ask::Track(id)) => {
                run = None;
                reader.choose(id);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return,
        }
        if let Some(playing) = &mut run
            && !playing.feed(&mut reader, now)
        {
            run = None;
        }
    }
}

/// Sound on its way to the server.
#[derive(Default)]
struct Queue {
    pairs: VecDeque<Pair>,
    /// Pairs the server has had.
    had: u64,
    /// There's no more to come.
    last: bool,
}
type Shared = Arc<(Mutex<Queue>, Condvar)>;

struct Run {
    ask: u64,
    from: Time,
    speed: f64,
    rate: u32,
    stretch: Stretch,
    queue: Shared,
    stream: pulse::Stream,
    /// The server's been told there's no more.
    told: bool,
    /// When the server was last asked how far it's got.
    asked: Option<Instant>,
    /// How far that was, in bytes, and since when.
    got: (i64, Instant),
}
impl Run {
    fn start(
        server: &pulse::Server,
        rate: u32,
        (from, speed, ask): (Time, f64, u64),
        muted: Arc<AtomicBool>,
    ) -> Option<Self> {
        let queue = Shared::default();
        let about = [
            ("media.role", "video"),
            ("application.icon_name", "io.github.Mars7x.Jellyfiche"),
        ];
        let ahead = (f64::from(rate) * SERVER) as u32 * PAIR as u32;
        let stream = server.play(rate, ahead, &about, feed(queue.clone(), muted))?;
        Some(Run {
            ask,
            from,
            speed,
            rate,
            stretch: Stretch::new(speed, rate),
            queue,
            stream,
            told: false,
            asked: None,
            got: (0, Instant::now()),
        })
    }

    /// Decodes a little more, or waits a little; false once it's all heard.
    fn feed(&mut self, reader: &mut Reader, now: &Now) -> bool {
        let most = (f64::from(self.rate) * AHEAD) as usize;
        let mut queue = lock(&self.queue.0);
        if queue.last || queue.pairs.len() >= most {
            // Room comes as the server takes some; a pause, whenever.
            let tick = Duration::from_millis(15);
            let waited = self.queue.1.wait_timeout(queue, tick);
            drop(waited);
        } else {
            drop(queue);
            let mut made = Vec::new();
            let more = reader.next(|sound| self.stretch.push(sound, |pair| made.push(pair)));
            queue = lock(&self.queue.0);
            queue.pairs.extend(made);
            queue.last = !more;
            drop(queue);
            self.stream.more();
        }
        // All of a very short sound may be less than the server waits for
        // before it starts.
        let queue = lock(&self.queue.0);
        let all = queue.last && queue.pairs.is_empty();
        drop(queue);
        if all && !self.told {
            self.told = true;
            self.stream.last();
        }
        // Sooner near its end, to know it.
        let every = Duration::from_millis(if all { 100 } else { 400 });
        let due = |asked: Instant| asked.elapsed() > every;
        if self.asked.is_none_or(due) {
            return self.listen(now);
        }
        true
    }

    /// Asks the server how far it's got; false once that's the end.
    fn listen(&mut self, now: &Now) -> bool {
        let Some(said) = self.stream.progress() else {
            return false;
        };
        let late = said.late as f64 / 1e6 * f64::from(self.rate);
        let heard = said.read.max(0) as f64 / PAIR as f64 - late;
        if said.read != self.got.0 {
            self.got = (said.read, Instant::now());
        }
        let queue = lock(&self.queue.0);
        let (had, all) = (queue.had, queue.last && queue.pairs.is_empty());
        drop(queue);
        let read = said.read.max(0) as u64 / PAIR as u64;
        // Since what it last took was heard, on speakers that lag.
        let lag = Duration::from_micros(said.late);
        let still = self.got.1.elapsed().saturating_sub(lag);
        if all && is_over(had, read, late, still) {
            now.set(Heard {
                ask: self.ask,
                at: Some((self.at(had as f64), Instant::now(), 0.)),
                ended: true,
            });
            return false;
        }
        if heard <= 0. {
            // Not a sound yet: soon.
            return true;
        }
        self.asked = Some(Instant::now());
        now.set(Heard {
            ask: self.ask,
            at: Some((self.at(heard), Instant::now(), self.speed)),
            ended: false,
        });
        true
    }

    /// The time in the file of a moment of its sound, by how many are before it.
    fn at(&self, heard: f64) -> Time {
        self.from + (heard / f64::from(self.rate) * self.speed * 1e9) as Time
    }
}
/// A pair's bytes.
const PAIR: usize = 8;

/// Gives the server its sound from the queue, silenced or not.
fn feed(queue: Shared, muted: Arc<AtomicBool>) -> pulse::Feed {
    // How loud, on its way to silence or back.
    let mut level = 1f32;
    Box::new(move |bytes| {
        let mut waiting = lock(&queue.0);
        let count = waiting.pairs.len().min(bytes.len() / PAIR);
        // Over a few milliseconds, so muting doesn't click.
        let wanted = if muted.load(Relaxed) { 0. } else { 1. };
        let places = bytes.as_chunks_mut::<PAIR>().0;
        for (bytes, pair) in places.iter_mut().zip(waiting.pairs.drain(..count)) {
            level += (wanted - level) * 0.004;
            bytes[..4].copy_from_slice(&(pair[0] * level).to_le_bytes());
            bytes[4..].copy_from_slice(&(pair[1] * level).to_le_bytes());
        }
        waiting.had += count as u64;
        queue.1.notify_one();
        count * PAIR
    })
}

impl MediaSource for Place {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        self.length()
    }
}

/// Longer than this, a sound's shape isn't worth all of its decoding.
const LOOKED_THROUGH: Time = 30 * 60 * 1_000_000_000;

/// How loud a file's sound is in each of `parts` of its length, from 0 to 1
/// for its loudest. None if it's very long, `left` says it's no longer
/// wanted, or there's hardly any sound in it.
pub fn shape(file: File, parts: usize, left: impl Fn() -> bool) -> Option<Vec<f32>> {
    let mut reader = Reader::open(Arc::new(file)).ok()?;
    let length = reader.length.filter(|length| *length <= LOOKED_THROUGH)?;
    let each = length as f64 / 1e9 * f64::from(reader.rate) / parts as f64;
    // The sum of each part's squares, and how many there were.
    let mut sums = vec![(0f64, 0u32); parts];
    let mut at = 0u64;
    while reader.next(|pairs| {
        for [one, other] in pairs {
            let part = ((at as f64 / each) as usize).min(parts - 1);
            sums[part].0 += f64::from(one * one + other * other);
            sums[part].1 += 1;
            at += 1;
        }
    }) {
        if left() {
            return None;
        }
    }
    let loud = |(sum, count): (f64, u32)| (sum / f64::from(count.max(1))).sqrt() as f32;
    let mut shape: Vec<f32> = sums.into_iter().map(loud).collect();
    let most = shape.iter().copied().fold(0., f32::max);
    if most.is_nan() || most < 1e-3 {
        return None;
    }
    for part in &mut shape {
        *part /= most;
    }
    Some(shape)
}

/// A file's sound, decoded a packet at a time.
pub struct Reader {
    format: Box<dyn FormatReader>,
    decoder: Decoder,
    track: u32,
    tracks: Vec<Track>,
    pub song: Song,
    pub rate: u32,
    pub length: Option<Time>,
    /// Sound before this is decoded and dropped, after a seek.
    from: Time,
    /// The tracks that start before the film does, and by how much.
    starts: Vec<(u32, Time)>,
    file: Arc<File>,
    /// It's been read to its end, from which some formats can't go back.
    over: bool,
    /// Nothing's been heard since it was opened or sent elsewhere.
    fresh: bool,
    /// Silence still to come before what's decoded: the sound starts later
    /// than the film, or than where it was sent.
    quiet: usize,
    samples: Vec<f32>,
    pairs: Vec<Pair>,
}
enum Decoder {
    Common(Box<dyn AudioDecoder>),
    /// With how its channels are laid out, kept to start it afresh by.
    Opus(Box<OpusMSDecoder>, ChannelLayout),
    Dolby(Box<filmcraft_ac3::Decoder>),
    /// DTS's core, which its higher forms have too; none until it's known how
    /// many channels.
    Dts(Option<Box<CoreStreamDecoder>>),
    /// With its configuration, kept to start it afresh by.
    Aac(Box<AacDecoder>, Vec<u8>),
}
fn aac(config: &[u8]) -> Option<AacDecoder> {
    AacDecoder::with_config_bytes(config).ok()
}
/// What an AAC track says of itself, made from the little a file did.
fn aac_config(rate: u32, channels: usize) -> Option<Vec<u8>> {
    let rate = u16::from(rusty_aac::sf_index_for_rate(rate)?);
    let channels = if channels == 8 { 7 } else { channels as u16 };
    Some(
        (2u16 << 11 | rate << 7 | channels << 3)
            .to_be_bytes()
            .to_vec(),
    )
}

/// What the file's tags say, in the newest of them.
fn song(format: &mut dyn FormatReader) -> Song {
    use symphonia::core::meta::StandardTag;
    let mut song = Song::default();
    let mut said = format.metadata();
    let Some(newest) = said.skip_to_latest() else {
        return song;
    };
    let tracks = newest.per_track.iter().map(|track| &track.metadata);
    for tag in std::iter::once(&newest.media)
        .chain(tracks)
        .flat_map(|about| &about.tags)
    {
        let (to, words) = match &tag.std {
            Some(StandardTag::TrackTitle(words)) => (&mut song.title, words),
            Some(StandardTag::Artist(words)) => (&mut song.artist, words),
            _ => continue,
        };
        let words = words.trim();
        if to.is_none() && !words.is_empty() {
            // It's drawn on one line, however long it says it is.
            *to = Some(words.chars().take(300).collect());
        }
    }
    song
}

fn format(file: Arc<File>) -> io::Result<Box<dyn FormatReader>> {
    let film = |movie: mp4::Movie| (movie.sounds, movie.length);
    let own = match container(&file)? {
        Container::Avi => Some(film(avi::open(&file)?)),
        Container::Flash => Some(film(flv::open(&file)?)),
        Container::Stream => Some(stream::heard(&file)?),
        Container::Mp4 | Container::Matroska => None,
    };
    if let Some((heard, length)) = own {
        return Ok(Box::new(Own::new(file, heard, length)?));
    }
    let stream = MediaSourceStream::new(Box::new(Place::new(file)), Default::default());
    symphonia::default::get_probe()
        .probe(&Hint::new(), stream, Default::default(), Default::default())
        .map_err(io::Error::other)
}

/// Old HE-AAC says half its rate, and its first frame the whole.
fn true_rate(file: &Arc<File>, id: u32, decoder: &Decoder, rate: u32) -> u32 {
    let Decoder::Aac(_, config) = decoder else {
        return rate;
    };
    let Some(mut probe) = aac(config).filter(|_| rate <= 24_000) else {
        return rate;
    };
    let Ok(mut format) = format(file.clone()) else {
        return rate;
    };
    for _ in 0..64 {
        let Ok(Some(packet)) = format.next_packet() else {
            break;
        };
        if packet.track_id == id
            && let Ok(sound) = probe.decode(&packet.data, None)
        {
            return sound.sample_rate;
        }
    }
    rate
}

impl Reader {
    pub fn open(file: Arc<File>) -> io::Result<Self> {
        let mut format = format(file.clone())?;
        let mut tracks = Vec::new();
        for track in format.tracks() {
            if track
                .codec_params
                .as_ref()
                .is_some_and(|c| c.audio().is_some())
                && decoder(track).is_some()
            {
                tracks.push(Track {
                    language: track.language.clone(),
                    id: track.id,
                });
            }
        }
        let preferred = format.default_track(TrackType::Audio).map(|t| t.id);
        let first = tracks
            .iter()
            .map(|track| track.id)
            .find(|id| Some(*id) == preferred)
            .or(tracks.first().map(|track| track.id))
            .ok_or(io::ErrorKind::Unsupported)?;
        let track = format.tracks().iter().find(|t| t.id == first);
        let (decoder, rate) = track.and_then(decoder).ok_or(io::ErrorKind::Unsupported)?;
        let length = track.and_then(|track| {
            let length = track.time_base?.calc_duration(track.duration?)?;
            Time::try_from(length.as_nanos()).ok()
        });
        let length = length.filter(|length| *length > 0);
        let length = length.or_else(|| mp4::lasts(&file, first).ok());
        let song = song(&mut *format);
        let rate = true_rate(&file, first, &decoder, rate);
        Ok(Reader {
            song,
            decoder,
            track: first,
            tracks,
            rate,
            length,
            from: 0,
            starts: mp4::starts(&file).unwrap_or_default(),
            file,
            over: false,
            fresh: true,
            quiet: 0,
            samples: Vec::new(),
            pairs: Vec::new(),
            format,
        })
    }

    fn choose(&mut self, id: u32) {
        let track = self.format.tracks().iter().find(|t| t.id == id);
        if let Some((decoder, rate)) = track.and_then(decoder) {
            let rate = true_rate(&self.file, id, &decoder, rate);
            (self.decoder, self.rate, self.track) = (decoder, rate, id);
        }
    }

    /// What of the track comes before the film's start.
    fn start(&self) -> Time {
        let mut starts = self.starts.iter();
        starts
            .find(|(id, _)| *id == self.track)
            .map_or(0, |(_, start)| *start)
    }

    /// Goes to a time: the next sound is what's heard then.
    pub fn seek(&mut self, to: Time) -> Option<()> {
        // A little before it, as most codecs build on the sound before.
        let early = (to + self.start() - 80_000_000).max(0);
        let to_time = SeekTo::Time {
            time: symphonia::core::units::Time::try_from_nanos_i128(early.into())?,
            track_id: Some(self.track),
        };
        if self.over {
            self.format = format(self.file.clone()).ok()?;
            self.over = false;
        }
        self.format.seek(SeekMode::Accurate, to_time).ok()?;
        match &mut self.decoder {
            Decoder::Common(decoder) => decoder.reset(),
            Decoder::Opus(decoder, layout) => {
                **decoder = OpusMSDecoder::with_layout(48_000, layout.clone()).ok()?;
            }
            Decoder::Dolby(decoder) => decoder.reset(),
            Decoder::Dts(decoder) => *decoder = None,
            Decoder::Aac(decoder, config) => **decoder = aac(config)?,
        }
        self.from = to;
        (self.fresh, self.quiet) = (true, 0);
        Some(())
    }

    /// Decodes the next packet; false after the last.
    pub fn next(&mut self, mut heard: impl FnMut(&[Pair])) -> bool {
        if self.quiet > 0 {
            let now = self.quiet.min(4096);
            heard(&[[0.; 2]; 4096][..now]);
            self.quiet -= now;
            if self.quiet == 0 {
                heard(&self.pairs);
            }
            return true;
        }
        // A file cut short has no more to give, which is its end.
        let Ok(Some(packet)) = self.format.next_packet() else {
            self.over = true;
            return false;
        };
        if packet.track_id != self.track {
            return true;
        }
        let track = self.format.tracks().iter().find(|t| t.id == self.track);
        let at = track
            .and_then(|track| track.time_base?.calc_time(packet.pts))
            .map_or(0, |time| time.as_nanos() as Time)
            - self.start();
        self.pairs.clear();
        // A broken packet is a moment's silence, not the end.
        if self.decode(&packet).is_none() {
            return true;
        }
        let early = (self.from - at) as f64 / 1e9 * f64::from(self.rate);
        let early = (early.max(0.) as usize).min(self.pairs.len());
        if std::mem::take(&mut self.fresh) && at > self.from {
            // No longer than all of it, whatever it says.
            // Its length leaves out what it waits before it begins.
            let waits = (-self.start()).max(0);
            let most = self.length.map_or(LOOKED_THROUGH, |all| all + waits);
            let late = (at - self.from).min(most) as f64 / 1e9 * f64::from(self.rate);
            self.quiet = late as usize;
            return true;
        }
        heard(&self.pairs[early..]);
        true
    }

    fn decode(&mut self, packet: &Packet) -> Option<()> {
        match &mut self.decoder {
            Decoder::Common(decoder) => {
                let sound = decoder.decode(packet).ok()?;
                let spread = Spread::of(sound.spec().channels());
                self.samples.clear();
                sound.copy_to_vec_interleaved(&mut self.samples);
                spread.fold(&self.samples, &mut self.pairs);
            }
            Decoder::Aac(decoder, _) => {
                let sound = decoder.decode(&packet.data, None).ok()?;
                let spread = Spread::film(sound.channels.into());
                spread.fold(&sound.samples, &mut self.pairs);
            }
            Decoder::Opus(decoder, layout) => {
                let channels = layout.nb_channels;
                self.samples.resize(OPUS * channels, 0.);
                let count = decoder.decode(&packet.data, OPUS, &mut self.samples);
                let sound = &self.samples[..count.ok()? * channels];
                Spread::vorbis(channels).fold(sound, &mut self.pairs);
            }
            Decoder::Dts(decoder) => {
                let header = parse_frame_header(&packet.data).ok()?;
                let channels = usize::from(header.channel_count()?);
                let decoder = match decoder {
                    Some(decoder) if decoder.channel_count() == channels => decoder,
                    decoder => decoder.insert(Box::new(CoreStreamDecoder::new(channels))),
                };
                let sound = decoder.decode_frame(&packet.data, &header).ok()?;
                let count = sound.iter().map(Vec::len).min().unwrap_or(0);
                let spread = Spread::dts(header.amode, channels);
                // Its deep channel's apart, and left out as others' are.
                self.pairs.extend((0..count).map(|i| {
                    let each = sound.iter().map(|channel| channel[i] as f32);
                    spread.pair(each.map(|sample| sample / 2f32.powi(31)))
                }));
            }
            Decoder::Dolby(decoder) => {
                let mut data = &packet.data[..];
                while let Ok(header) = filmcraft_ac3::parse_header(data) {
                    let (frame, rest) = data.split_at_checked(header.frame_bytes)?;
                    if let Ok(sound) = decoder.decode(frame)
                        && !sound.channels.is_empty()
                    {
                        let spread = Spread::dolby(&sound.header);
                        let count = sound.channels.iter().map(Vec::len).min().unwrap_or(0);
                        self.pairs.extend(
                            (0..count).map(|i| {
                                spread.pair(sound.channels.iter().map(|channel| channel[i]))
                            }),
                        );
                    }
                    data = rest;
                }
            }
        }
        Some(())
    }
}

/// What decodes a track, and the rate it does so at.
fn decoder(track: &symphonia::core::formats::Track) -> Option<(Decoder, u32)> {
    let params = track.codec_params.as_ref()?.audio()?;
    let rate = params.sample_rate.unwrap_or(48_000);
    match params.codec {
        id::CODEC_ID_OPUS => {
            let head = params.extra_data.as_deref().unwrap_or_default();
            // Some files leave the header out: two channels, then.
            let layout = ChannelLayout::from_opus_head(head)
                .or_else(|_| ChannelLayout::surround(2, 0))
                .ok()?;
            let decoder = OpusMSDecoder::with_layout(48_000, layout.clone()).ok()?;
            Some((Decoder::Opus(Box::new(decoder), layout), 48_000))
        }
        id::CODEC_ID_AAC => {
            let channels = params.channels.as_ref().map_or(2, Channels::count);
            let config = match params.extra_data.as_deref() {
                Some(config) if config.len() >= 2 => config.to_vec(),
                _ => aac_config(rate, channels)?,
            };
            let decoder = aac(&config)?;
            let rate = decoder.output_sample_rate().unwrap_or(rate);
            Some((Decoder::Aac(Box::new(decoder), config), rate))
        }
        id::CODEC_ID_DCA => Some((Decoder::Dts(None), rate)),
        id::CODEC_ID_AC3 | id::CODEC_ID_EAC3 => Some((
            Decoder::Dolby(Box::new(filmcraft_ac3::Decoder::new())),
            rate,
        )),
        _ => {
            let options = AudioDecoderOptions::default();
            let decoder = symphonia::default::get_codecs().make_audio_decoder(params, &options);
            Some((Decoder::Common(decoder.ok()?), rate))
        }
    }
}

/// The longest an Opus packet goes on for: 120 ms.
const OPUS: usize = 5760;

/// How much of each channel goes left and right.
struct Spread(Vec<Pair>);
/// The middle, and the sides behind, are heard from both, or from one, at
/// this much, as ITU-R BS.775 has it.
const SHARED: f32 = std::f32::consts::FRAC_1_SQRT_2;
const MIDDLE: Pair = [SHARED, SHARED];
/// The deep channel is left out, as players do: it doubles what others have.
const DEEP: Pair = [0., 0.];

impl Spread {
    fn new(mut gains: Vec<Pair>) -> Self {
        // All of them loud at once mustn't be past the loudest.
        let most = [0, 1]
            .map(|side| gains.iter().map(|gain| gain[side]).sum::<f32>())
            .into_iter()
            .fold(1., f32::max);
        if gains.len() == 1 {
            gains = vec![[1., 1.]];
        } else {
            gains.iter_mut().flatten().for_each(|gain| *gain /= most);
        }
        Spread(gains)
    }
    fn of(channels: &Channels) -> Self {
        let Channels::Positioned(places) = channels else {
            return Self::plain(channels.count());
        };
        Self::new(places.iter().map(place).collect())
    }
    /// Channels nobody named: the first two are left and right.
    fn plain(count: usize) -> Self {
        let sides = [[1., 0.], [0., 1.]];
        Self::new((0..count).map(|i| *sides.get(i).unwrap_or(&DEEP)).collect())
    }
    /// Vorbis's order, which Opus has too.
    fn vorbis(count: usize) -> Self {
        let (left, right) = ([1., 0.], [0., 1.]);
        let (back_left, back_right) = ([SHARED, 0.], [0., SHARED]);
        Self::new(match count {
            3 => vec![left, MIDDLE, right],
            4 => vec![left, right, back_left, back_right],
            5 | 6 => [left, MIDDLE, right, back_left, back_right, DEEP][..count].to_vec(),
            7 => vec![left, MIDDLE, right, back_left, back_right, MIDDLE, DEEP],
            8 => vec![
                left, MIDDLE, right, back_left, back_right, back_left, back_right, DEEP,
            ],
            _ => return Self::plain(count),
        })
    }
    /// The decoder gives them in this order: left, right, middle, deep,
    /// then what's behind.
    fn dolby(header: &filmcraft_ac3::Header) -> Self {
        let mode = header.acmod;
        let mut gains = match mode {
            1 => vec![MIDDLE],
            _ => vec![[1., 0.], [0., 1.]],
        };
        if matches!(mode, 3 | 5 | 7) {
            gains.push(MIDDLE);
        }
        if header.lfeon {
            gains.push(DEEP);
        }
        match mode {
            4 | 5 => gains.push([SHARED * SHARED; 2]),
            6 | 7 => gains.extend([[SHARED, 0.], [0., SHARED]]),
            _ => {}
        }
        Self::new(gains)
    }
    /// DTS's order (ETSI TS 102 114, table 5-4), by its number for it.
    fn dts(kind: u8, channels: usize) -> Self {
        let (left, right) = ([1., 0.], [0., 1.]);
        let behind = [[SHARED, 0.], [0., SHARED]];
        Self::new(match kind {
            0 => vec![MIDDLE],
            1..=4 => vec![left, right],
            5 => vec![MIDDLE, left, right],
            6 => vec![left, right, [SHARED * SHARED; 2]],
            7 => vec![MIDDLE, left, right, [SHARED * SHARED; 2]],
            8 => vec![left, right, behind[0], behind[1]],
            9 => vec![MIDDLE, left, right, behind[0], behind[1]],
            _ => return Self::plain(channels),
        })
    }
    /// The order films have theirs in: left, right, the middle, the deep one,
    /// then what's behind and beside.
    fn film(channels: usize) -> Self {
        let (left, right) = ([1., 0.], [0., 1.]);
        let behind = [[SHARED, 0.], [0., SHARED]];
        let mut gains = vec![left, right];
        match channels {
            0 | 1 => gains = vec![MIDDLE],
            2 => {}
            3 => gains.push(MIDDLE),
            4 => gains.extend([MIDDLE, [SHARED * SHARED; 2]]),
            5 => gains.extend([MIDDLE, behind[0], behind[1]]),
            6 => gains.extend([MIDDLE, DEEP, behind[0], behind[1]]),
            7 => gains.extend([MIDDLE, DEEP, [SHARED * SHARED; 2], behind[0], behind[1]]),
            _ => {
                gains.extend([MIDDLE, DEEP, behind[0], behind[1], behind[0], behind[1]]);
                gains.resize(channels, DEEP);
            }
        }
        Self::new(gains)
    }
    fn pair(&self, channels: impl Iterator<Item = f32>) -> Pair {
        let mut pair = [0.; 2];
        for (sample, gain) in channels.zip(&self.0) {
            pair[0] += sample * gain[0];
            pair[1] += sample * gain[1];
        }
        pair
    }
    fn fold(&self, samples: &[f32], pairs: &mut Vec<Pair>) {
        if let ([[1., 0.], [0., 1.]], (both, [])) = (&self.0[..], samples.as_chunks::<2>()) {
            return pairs.extend_from_slice(both);
        }
        let moments = samples.chunks_exact(self.0.len().max(1));
        pairs.extend(moments.map(|moment| self.pair(moment.iter().copied())));
    }
}
/// Where a named channel is heard.
fn place(place: Position) -> Pair {
    let left = Position::FRONT_LEFT | Position::FRONT_LEFT_CENTER;
    let right = Position::FRONT_RIGHT | Position::FRONT_RIGHT_CENTER;
    let back_left = Position::REAR_LEFT | Position::SIDE_LEFT;
    let back_right = Position::REAR_RIGHT | Position::SIDE_RIGHT;
    match place {
        p if left.contains(p) => [1., 0.],
        p if right.contains(p) => [0., 1.],
        p if back_left.contains(p) => [SHARED, 0.],
        p if back_right.contains(p) => [0., SHARED],
        Position::LFE1 => DEEP,
        _ => MIDDLE,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What's heard of each channel alone: left, right, or both.
    fn heard(spread: &Spread) -> String {
        let count = spread.0.len();
        let one = |which: usize| {
            let pair = spread.pair((0..count).map(|i| f32::from(u8::from(i == which))));
            match pair.map(|side| side > 0.) {
                [true, true] => 'b',
                [true, false] => 'l',
                [false, true] => 'r',
                [false, false] => '-',
            }
        };
        (0..count).map(one).collect()
    }
    #[test]
    fn every_channel_is_heard_on_its_own_side() {
        assert_eq!(heard(&Spread::film(6)), "lrb-lr");
        assert_eq!(heard(&Spread::film(8)), "lrb-lrlr");
        assert_eq!(heard(&Spread::dts(9, 5)), "blrlr");
        assert_eq!(heard(&Spread::vorbis(6)), "lbrlr-");
        for channels in 1..=8 {
            assert_eq!(heard(&Spread::film(channels)).len(), channels);
        }
    }
    #[test]
    fn a_sound_is_over_once_its_last_block_is() {
        let moment = Duration::from_millis(1);
        // All of it's been taken, but not all heard yet; then it has.
        assert!(!is_over(9000, 9000, 1500., moment));
        assert!(is_over(9000, 9000, 0., moment));
        // The rest of the last block is never said to be taken.
        assert!(!is_over(43200, 40960, 800., moment));
        assert!(is_over(43200, 40960, 800., 2 * STOPPED));
        // A server that's stopped well before the end has only stalled.
        assert!(!is_over(90000, 40960, 0., Duration::from_secs(5)));
        // One that's shorter than a block has longer to begin.
        assert!(!is_over(2400, 0, 0., 8 * STOPPED));
        assert!(is_over(2400, 0, 0., 17 * STOPPED));
    }
    #[test]
    fn all_channels_at_once_are_no_louder_than_one() {
        for spread in [Spread::film(8), Spread::dts(9, 5), Spread::vorbis(8)] {
            let pair = spread.pair(std::iter::repeat_n(1., spread.0.len()));
            assert!(pair.iter().all(|side| *side <= 1.001), "{pair:?}");
        }
    }
}
