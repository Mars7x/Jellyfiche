//! Sound to the desktop's sound server, in PulseAudio's own language, which
//! PipeWire speaks too: only what playing one sound at a time needs of it.
//!
//! Everything goes over one socket. A message is 20 bytes that say how long it
//! is and which stream it's for, then either sound or a command, whose values
//! each follow a letter for their kind. The server asks for sound as it has
//! room for it.
use std::{
    io::{self, BufReader, Read, Write},
    net::Shutdown,
    os::unix::net::UnixStream,
    path::PathBuf,
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// The version of the language spoken: PulseAudio 1.0's (2011) and on.
const VERSION: u32 = 20;
/// The oldest server that takes what we say.
const OLDEST: u32 = 18;
/// How long the server has to answer, or to take what it asked for.
const PATIENCE: Duration = Duration::from_secs(2);
/// A command's stream, and "whatever you think" for a number.
const NONE: u32 = u32::MAX;
/// Longer than any answer to what's asked here.
const LONGEST: usize = 1 << 20;

const ERROR: u32 = 0;
const REPLY: u32 = 2;
const CREATE: u32 = 3;
const DELETE: u32 = 4;
const AUTH: u32 = 8;
const NAME: u32 = 9;
const LATENCY: u32 = 14;
const TRIGGER: u32 = 43;
const REQUEST: u32 = 61;
const KILLED: u32 = 64;

/// Fills in as much sound as there is, a whole number of moments of it, and
/// says how many bytes that was.
pub(crate) type Feed = Box<dyn FnMut(&mut [u8]) -> usize + Send>;

/// A connection to the sound server. Dropped, it's closed.
pub(crate) struct Server(Arc<Link>);

struct Link {
    out: Mutex<Out>,
    said: Mutex<Said>,
    heard: Condvar,
}
/// What's written to.
struct Out {
    socket: UnixStream,
    playing: Option<Playing>,
}
struct Playing {
    /// The command that made it, then the stream it was given.
    made_by: u32,
    stream: Option<u32>,
    /// How many bytes the server has room for.
    wanted: usize,
    feed: Feed,
}
/// What's been said by the server.
#[derive(Default)]
struct Said {
    last: u32,
    waited: Option<u32>,
    answer: Option<Option<Vec<u8>>>,
    /// The server has gone, or has ended the stream.
    gone: bool,
}

/// How far a stream has got.
pub(crate) struct Progress {
    /// Bytes the server has taken from the stream.
    pub read: i64,
    /// How long those take to be heard, in microseconds.
    pub late: u64,
}

fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where the server listens: where `PULSE_SERVER` says, or the usual place.
fn socket() -> Option<PathBuf> {
    let said = std::env::var("PULSE_SERVER").unwrap_or_default();
    if !said.is_empty() {
        // A list of places, each perhaps for one machine alone ("{id}unix:…").
        return said.split_whitespace().find_map(|server| {
            let place = server.rsplit_once('}').map_or(server, |(_, place)| place);
            let path = place.strip_prefix("unix:").unwrap_or(place);
            path.starts_with('/').then(|| path.into())
        });
    }
    let folder = match std::env::var_os("PULSE_RUNTIME_PATH") {
        Some(folder) => folder.into(),
        None => PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("pulse"),
    };
    Some(folder.join("native"))
}

/// What shows a PulseAudio server it's the same person. PipeWire doesn't look
/// at it, but turns away one that isn't as long as it should be.
fn cookie() -> Vec<u8> {
    let given = std::env::var_os("PULSE_COOKIE").map(PathBuf::from);
    let home = std::env::home_dir().unwrap_or_default();
    let usual = [".config/pulse/cookie", ".pulse-cookie"].map(|name| home.join(name));
    let mut places = given.into_iter().chain(usual);
    let mut cookie = places
        .find_map(|place| std::fs::read(place).ok())
        .unwrap_or_default();
    cookie.resize(256, 0);
    cookie
}

impl Server {
    /// Connects to the desktop's sound server, as the app called `name`.
    pub(crate) fn connect(name: &str) -> io::Result<Self> {
        let place = socket().ok_or(io::ErrorKind::NotFound)?;
        Self::greet(UnixStream::connect(place)?, &cookie(), name)
    }

    fn greet(socket: UnixStream, cookie: &[u8], name: &str) -> io::Result<Self> {
        socket.set_write_timeout(Some(PATIENCE))?;
        socket.set_read_timeout(Some(PATIENCE))?;
        let mut from = BufReader::new(socket.try_clone()?);
        let link = Arc::new(Link {
            out: Mutex::new(Out {
                socket,
                playing: None,
            }),
            said: Mutex::default(),
            heard: Condvar::new(),
        });
        // In turn, before anything listens for more.
        let mut ask = |command, body: Body| {
            let number = link.send(command, body)?;
            loop {
                let (_, message) = read(&mut from)?;
                let mut said = Values(&message);
                let kind = said.number();
                if said.number() == Some(number) {
                    return match kind {
                        Some(REPLY) => Ok(said.0.to_vec()),
                        _ => Err(io::Error::from(io::ErrorKind::PermissionDenied)),
                    };
                }
            }
        };
        let version = ask(AUTH, Body::default().number(VERSION).bytes(cookie))?;
        let version = Values(&version).number().unwrap_or(0) & 0xffff;
        if version < OLDEST {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let id = std::process::id().to_string();
        let about = [
            ("application.name", name),
            ("application.process.id", id.as_str()),
        ];
        ask(NAME, Body::default().about(&about))?;
        from.get_ref().set_read_timeout(None)?;
        let listening = link.clone();
        std::thread::Builder::new()
            .name("sound server".into())
            .spawn(move || {
                let _ = listening.listen(from);
                lock(&listening.said).gone = true;
                listening.heard.notify_all();
            })?;
        Ok(Server(link))
    }

    /// Whether there's no more to be had of it.
    pub(crate) fn gone(&self) -> bool {
        lock(&self.0.said).gone
    }

    /// Plays what `feed` gives: two channels of 32-bit floats, `rate` a second,
    /// with `ahead` bytes of it kept at the server. One at a time.
    pub(crate) fn play(
        &self,
        rate: u32,
        ahead: u32,
        about: &[(&str, &str)],
        feed: Feed,
    ) -> Option<Stream> {
        let link = &self.0;
        let mut body = Body::default();
        // Little-endian floats, in two channels: front left and front right.
        body.0.extend([b'a', 5, 2]);
        body.0.extend(rate.to_be_bytes());
        body.0.extend([b'm', 2, 1, 2]);
        body = body.number(NONE).text("@DEFAULT_SINK@");
        body = body.number(NONE).no().number(ahead).number(NONE);
        body = body.number(NONE).number(0);
        // Silence, but it's said below that this isn't to be used: the volume
        // is the one the desktop remembers for the app.
        body.0.extend([b'v', 2, 0, 0, 0, 0, 0, 0, 0, 0]);
        // Nine things about how it's mixed and moved, all as usual.
        body = (0..9).fold(body, |body, _| body.no()).about(about);
        // No volume, no early requests; not muted either way, nor about the
        // speakers sleeping; no relative volume, nor sound for them to decode.
        body = (0..7).fold(body, |body, _| body.no());

        let number = link.number();
        lock(&link.out).playing = Some(Playing {
            made_by: number,
            stream: None,
            wanted: 0,
            feed,
        });
        let made = link.ask(number, CREATE, body);
        let Some(stream) = made.and_then(|said| Values(&said).number()) else {
            lock(&link.out).playing = None;
            return None;
        };
        Some(Stream {
            link: link.clone(),
            stream,
        })
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        // Which ends the thread that listens to it.
        let _ = lock(&self.0.out).socket.shutdown(Shutdown::Both);
    }
}

/// A sound being played. Dropped, it stops at once.
pub(crate) struct Stream {
    link: Arc<Link>,
    stream: u32,
}
impl Stream {
    /// There's more in the feed than there was.
    pub(crate) fn more(&self) {
        lock(&self.link.out).fill();
    }
    /// There's no more to come: what the server has is played, however little.
    pub(crate) fn last(&self) {
        let _ = self.link.send(TRIGGER, Body::default().number(self.stream));
    }
    /// How far it's got; None if the server's gone.
    pub(crate) fn progress(&self) -> Option<Progress> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let mut body = Body::default().number(self.stream);
        body.0.push(b'T');
        body.0.extend((now.as_secs() as u32).to_be_bytes());
        body.0.extend(now.subsec_micros().to_be_bytes());
        let said = self.link.ask(self.link.number(), LATENCY, body)?;
        let mut said = Values(&said);
        // How late sound is heard, and how late it would be recorded; whether
        // it's playing; the time here and there; bytes written, and read.
        let late = said.long(b'U')?;
        said.long(b'U')?;
        said.skip(1)?;
        said.long(b'T')?;
        said.long(b'T')?;
        said.long(b'r')?;
        let read = said.long(b'r')? as i64;
        Some(Progress { read, late })
    }
}
impl Drop for Stream {
    fn drop(&mut self) {
        lock(&self.link.out).playing = None;
        let _ = self.link.send(DELETE, Body::default().number(self.stream));
    }
}

impl Link {
    /// The next command's number.
    fn number(&self) -> u32 {
        let mut said = lock(&self.said);
        said.last += 1;
        said.last
    }

    /// Sends a command, whose answer isn't waited for.
    fn send(&self, command: u32, body: Body) -> io::Result<u32> {
        let number = self.number();
        self.write(command, number, &body)?;
        Ok(number)
    }

    fn write(&self, command: u32, number: u32, body: &Body) -> io::Result<()> {
        let sent = lock(&self.out).command(command, number, body);
        if sent.is_err() {
            lock(&self.said).gone = true;
        }
        sent
    }

    /// Sends a command and waits for its answer: None if it's refused, or
    /// none comes.
    fn ask(&self, number: u32, command: u32, body: Body) -> Option<Vec<u8>> {
        let mut said = lock(&self.said);
        said.waited = Some(number);
        said.answer = None;
        drop(said);
        self.write(command, number, &body).ok()?;
        let said = lock(&self.said);
        let waiting = |said: &mut Said| said.answer.is_none() && !said.gone;
        let waited = self.heard.wait_timeout_while(said, PATIENCE, waiting);
        let mut said = waited.unwrap_or_else(PoisonError::into_inner).0;
        said.waited = None;
        said.answer.take()?
    }

    /// Does as the server says, until it's gone.
    fn listen(&self, mut from: BufReader<UnixStream>) -> io::Result<()> {
        loop {
            let (stream, message) = read(&mut from)?;
            if stream != NONE {
                continue;
            }
            let mut said = Values(&message);
            let (Some(kind), Some(number)) = (said.number(), said.number()) else {
                continue;
            };
            match kind {
                REPLY | ERROR => {
                    let answer = (kind == REPLY).then(|| said.0.to_vec());
                    let mut out = lock(&self.out);
                    if let Some(playing) = &mut out.playing
                        && playing.made_by == number
                        && kind == REPLY
                    {
                        // Its stream, a number of the server's own, and how
                        // much it wants to begin with.
                        playing.stream = said.number();
                        said.number();
                        playing.wanted += said.number().unwrap_or(0) as usize;
                        out.fill();
                    }
                    drop(out);
                    let mut said = lock(&self.said);
                    if said.waited == Some(number) {
                        said.answer = Some(answer);
                        self.heard.notify_all();
                    }
                }
                REQUEST | KILLED => {
                    let stream = said.number();
                    let mut out = lock(&self.out);
                    if let Some(playing) = &mut out.playing
                        && playing.stream == stream
                        && stream.is_some()
                    {
                        if kind == KILLED {
                            return Ok(());
                        }
                        playing.wanted += said.number().unwrap_or(0) as usize;
                        out.fill();
                    }
                }
                _ => {}
            }
        }
    }
}

impl Out {
    fn message(&mut self, stream: u32, body: &[u8]) -> io::Result<()> {
        let mut message = Vec::with_capacity(20 + body.len());
        for word in [body.len() as u32, stream, 0, 0, 0] {
            message.extend(word.to_be_bytes());
        }
        message.extend_from_slice(body);
        let sent = self.socket.write_all(&message);
        if sent.is_err() {
            // Half a message may have gone: nothing after it would be
            // understood.
            let _ = self.socket.shutdown(Shutdown::Both);
        }
        sent
    }
    fn command(&mut self, command: u32, number: u32, body: &Body) -> io::Result<()> {
        let mut message = Body::default().number(command).number(number);
        message.0.extend_from_slice(&body.0);
        self.message(NONE, &message.0)
    }
    /// Sends as much sound as there is and is wanted.
    fn fill(&mut self) {
        /// A moment of sound: two floats.
        const MOMENT: usize = 8;
        const MOST: usize = 64 << 10;
        while let Some(playing) = &mut self.playing
            && let Some(stream) = playing.stream
            && playing.wanted >= MOMENT
        {
            let mut sound = vec![0; playing.wanted.min(MOST) / MOMENT * MOMENT];
            let count = (playing.feed)(&mut sound);
            if count == 0 {
                return;
            }
            playing.wanted -= count;
            if self.message(stream, &sound[..count]).is_err() {
                return;
            }
        }
    }
}

/// The next message: the stream it's for, and what it holds.
fn read(from: &mut impl Read) -> io::Result<(u32, Vec<u8>)> {
    let mut head = [0; 20];
    from.read_exact(&mut head)?;
    let words = head.as_chunks::<4>().0;
    let length = u32::from_be_bytes(words[0]) as usize;
    if length > LONGEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    Ok((u32::from_be_bytes(words[1]), body))
}

/// A command's values, as they're written.
#[derive(Default)]
struct Body(Vec<u8>);
impl Body {
    fn number(mut self, number: u32) -> Self {
        self.0.push(b'L');
        self.0.extend(number.to_be_bytes());
        self
    }
    fn no(mut self) -> Self {
        self.0.push(b'0');
        self
    }
    fn text(mut self, text: &str) -> Self {
        self.0.push(b't');
        self.0.extend_from_slice(text.as_bytes());
        self.0.push(0);
        self
    }
    fn bytes(mut self, bytes: &[u8]) -> Self {
        self.0.push(b'x');
        self.0.extend((bytes.len() as u32).to_be_bytes());
        self.0.extend_from_slice(bytes);
        self
    }
    /// Names and what they are, each ending in a zero.
    fn about(mut self, about: &[(&str, &str)]) -> Self {
        self.0.push(b'P');
        for (name, is) in about {
            let is = [is.as_bytes(), &[0]].concat();
            self = self.text(name).number(is.len() as u32).bytes(&is);
        }
        self.0.push(b'N');
        self
    }
}

/// A command's values, as they're read.
struct Values<'a>(&'a [u8]);
impl Values<'_> {
    fn skip(&mut self, count: usize) -> Option<()> {
        self.0 = self.0.get(count..)?;
        Some(())
    }
    fn number(&mut self) -> Option<u32> {
        let number = self.0.strip_prefix(b"L")?.first_chunk()?;
        let number = u32::from_be_bytes(*number);
        self.skip(5)?;
        Some(number)
    }
    /// One of the kinds that are eight bytes long.
    fn long(&mut self, kind: u8) -> Option<u64> {
        let long = self.0.strip_prefix(&[kind])?.first_chunk()?;
        let long = u64::from_be_bytes(*long);
        self.skip(9)?;
        Some(long)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, channel};

    /// A sound server that takes one stream and asks for `wants` at first, then
    /// as much again each time it's told how far it's got. What it's sent
    /// comes back: each command's kind, and each piece of sound's length.
    fn server(version: u32, wants: u32) -> (UnixStream, Receiver<Result<usize, u32>>) {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let (sent, got) = channel();
        std::thread::spawn(move || {
            let mut from = BufReader::new(theirs.try_clone().unwrap());
            let mut out = Out {
                socket: theirs,
                playing: None,
            };
            while let Ok((stream, message)) = read(&mut from) {
                if stream != NONE {
                    assert_eq!(stream, 7);
                    let _ = sent.send(Ok(message.len()));
                    continue;
                }
                let mut said = Values(&message);
                let (kind, number) = (said.number().unwrap(), said.number().unwrap());
                let _ = sent.send(Err(kind));
                let answer = match kind {
                    AUTH => Body::default().number(version),
                    CREATE => Body::default().number(7).number(1).number(wants),
                    LATENCY => {
                        let request = Body::default().number(7).number(wants);
                        let _ = out.command(REQUEST, NONE, &request);
                        let mut body = Body(vec![b'U']);
                        body.0.extend(1500u64.to_be_bytes());
                        body.0.push(b'U');
                        body.0.extend([0; 8]);
                        body.0.push(b'1');
                        for kind in *b"TTr" {
                            body.0.push(kind);
                            body.0.extend([0; 8]);
                        }
                        body.0.push(b'r');
                        body.0.extend(4096i64.to_be_bytes());
                        body
                    }
                    _ => Body::default(),
                };
                // Gone by now, perhaps, with more it said still to be read.
                let _ = out.command(REPLY, number, &answer);
            }
        });
        (ours, got)
    }

    #[test]
    fn sound_is_sent_as_its_asked_for() {
        let (socket, got) = server(35, 100);
        let server = Server::greet(socket, b"secret", "Jellyfiche").unwrap();
        let left = Arc::new(Mutex::new(0usize));
        let there = left.clone();
        let feed = Box::new(move |into: &mut [u8]| {
            let mut there = there.lock().unwrap();
            let count = into.len().min(*there);
            *there -= count;
            count
        });
        let stream = server.play(48000, 1000, &[("media.role", "video")], feed);
        let stream = stream.unwrap();
        // Nothing to send yet; then whole moments of it, and no more than asked.
        *left.lock().unwrap() = 160;
        stream.more();
        stream.more();
        let progress = stream.progress().unwrap();
        assert_eq!((progress.read, progress.late), (4096, 1500));
        stream.last();
        assert!(!server.gone());
        drop(stream);
        drop(server);
        let got: Vec<_> = got.iter().collect();
        let sound: Vec<_> = got.iter().filter_map(|got| got.ok()).collect();
        assert_eq!(sound, [96, 64]);
        let commands: Vec<_> = got.iter().filter_map(|got| got.err()).collect();
        assert_eq!(commands, [AUTH, NAME, CREATE, LATENCY, TRIGGER, DELETE]);
    }

    #[test]
    fn a_server_thats_too_old_or_gone_is_nothing_to_wait_for() {
        let (socket, _got) = server(12, 100);
        assert!(Server::greet(socket, b"", "Jellyfiche").is_err());

        let (socket, _got) = server(35, 100);
        let closing = socket.try_clone().unwrap();
        let server = Server::greet(socket, b"", "Jellyfiche").unwrap();
        let stream = server.play(48000, 1000, &[], Box::new(|_| 0)).unwrap();
        closing.shutdown(Shutdown::Both).unwrap();
        let start = std::time::Instant::now();
        assert!(stream.progress().is_none());
        assert!(start.elapsed() < PATIENCE);
        assert!(server.gone());
    }
}
