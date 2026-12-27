//! Network locations through GVfs, as GNOME's Files reaches them: an
//! address such as smb://server/share or sftp://host is mounted with `gio`
//! and browsed through the folder GVfs shows it at, under
//! /run/user/<id>/gvfs.
use jellyfiche_core::outside;
use std::{
    io::{self, BufRead, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex, PoisonError, mpsc},
    time::{Duration, Instant},
};
/// `gio mount -o`, which prints a line whenever a volume or mount comes or
/// goes and otherwise runs until it's stopped: dropping this stops it, and
/// so does Jellyfiche ending, however it ends.
pub struct DeviceWatch {
    running: Arc<Mutex<Option<Child>>>,
    /// Closed on drop, which wakes the thread between two tries.
    stop: Option<mpsc::Sender<()>>,
}
impl DeviceWatch {
    /// Calls `changed` for each line. Without `gio`, or once it stops by
    /// itself, tries again a minute later.
    pub fn start(gio: String, changed: impl Fn() + Send + 'static) -> Self {
        let running = Arc::new(Mutex::new(None));
        let (stop, stopped) = mpsc::channel::<()>();
        let ours = running.clone();
        std::thread::spawn(move || {
            let locked = || ours.lock().unwrap_or_else(PoisonError::into_inner);
            loop {
                let mut child = locked();
                // Dropped before or while it started: under the lock, so
                // either this sees it or the drop sees the child.
                if stopped.try_recv() == Err(mpsc::TryRecvError::Disconnected) {
                    return;
                }
                let out = match spawn_watch(&gio) {
                    Ok(mut started) => {
                        let out = started.stdout.take();
                        *child = Some(started);
                        out
                    }
                    Err(_) => None,
                };
                drop(child);
                if let Some(out) = out {
                    for _ in io::BufReader::new(out).lines().map_while(Result::ok) {
                        changed();
                    }
                }
                end(&mut locked());
                let wait = stopped.recv_timeout(Duration::from_secs(60));
                if wait == Err(mpsc::RecvTimeoutError::Disconnected) {
                    return;
                }
            }
        });
        DeviceWatch {
            running,
            stop: Some(stop),
        }
    }
}
impl Drop for DeviceWatch {
    fn drop(&mut self) {
        self.stop = None;
        end(&mut self.running.lock().unwrap_or_else(PoisonError::into_inner));
    }
}
/// Stops `child` and reaps it.
fn end(child: &mut Option<Child>) {
    if let Some(mut child) = child.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}
/// Starts `gio mount -o`, to be ended by the kernel along with the thread
/// that starts it, which reads it for as long as it runs: so when Jellyfiche
/// quits, crashes or is killed, it isn't left behind.
#[allow(unsafe_code)]
fn spawn_watch(gio: &str) -> io::Result<Child> {
    use std::os::unix::process::CommandExt;
    let jellyfiche = std::process::id();
    let mut command = outside::command(gio, ENGLISH);
    command
        .args(["mount", "-o"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Only async-signal-safe calls between fork and exec: prctl, getppid.
    unsafe {
        command.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) == -1 {
                return Err(io::Error::last_os_error());
            }
            // Jellyfiche went before that was set: nothing would end it.
            if libc::getppid() as u32 != jellyfiche {
                return Err(io::Error::from_raw_os_error(libc::ESRCH));
            }
            Ok(())
        });
    }
    command.spawn()
}
/// A mounted network location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Share {
    /// What GVfs calls it: "photos on nas", "example.com".
    pub name: String,
    pub uri: String,
    /// Where it is browsed.
    pub path: PathBuf,
}
/// What a login asks for, when a server wants one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Login {
    pub user: String,
    pub password: String,
}
/// What was chosen, by its place, and the question that was the answer to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub question: String,
    pub chosen: usize,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Mounted {
    /// Mounted (or already was), and browsed here.
    At(PathBuf),
    /// The server asks who is connecting.
    NeedsLogin,
    /// The server asks something only the person can answer, such as
    /// whether to trust a host it hasn't seen: the question and its choices.
    Question(String, Vec<String>),
}
/// The schemes GVfs mounts, as typed in the location bar.
const SCHEMES: [&str; 10] = [
    "smb", "sftp", "ssh", "ftp", "ftps", "dav", "davs", "afp", "nfs", "webdav",
];
/// Whether `text` is a network address Jellyfiche can connect to.
pub fn is_address(text: &str) -> bool {
    text.split_once("://")
        .is_some_and(|(scheme, rest)| SCHEMES.contains(&scheme) && !rest.is_empty())
}
/// GVfs's spelling: ssh is sftp, webdav is dav.
fn normalise(uri: &str) -> String {
    let uri = uri.trim();
    for (from, to) in [("ssh://", "sftp://"), ("webdav://", "dav://")] {
        if let Some(rest) = uri.strip_prefix(from) {
            return format!("{to}{rest}");
        }
    }
    uri.to_owned()
}
/// An address without the password in it, and that password with who it's for:
/// left in, it would show on screen, and to every program that's running.
pub fn without_password(uri: &str) -> (String, Option<Login>) {
    let whole = || (uri.to_owned(), None);
    let Some((scheme, rest)) = uri.split_once("://") else {
        return whole();
    };
    let (host, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let Some(((user, password), host)) = host
        .rsplit_once('@')
        .and_then(|(who, host)| Some((who.split_once(':')?, host)))
    else {
        return whole();
    };
    // "%40" is a character an address can't hold as it is.
    let plain = |text: &str| {
        let mut parts = text.split('%');
        let mut bytes = parts.next().unwrap_or_default().as_bytes().to_vec();
        for part in parts {
            let code = part
                .get(..2)
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            match code {
                Some(code) => {
                    bytes.push(code);
                    bytes.extend(&part.as_bytes()[2..]);
                }
                None => bytes.extend(format!("%{part}").bytes()),
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let login = Login {
        user: plain(user),
        password: plain(password),
    };
    (format!("{scheme}://{user}@{host}{path}"), Some(login))
}
/// Has a program answer in English, whatever the desktop's language: what it
/// says is read. An empty `LANGUAGE` is as none.
const ENGLISH: &[(&str, &str)] = &[("LC_ALL", "C.UTF-8"), ("LANGUAGE", "")];

/// GIO's own program, `gio`, on the computer itself: what's mounted, and each
/// type's app, are the desktop's to say.
pub fn gio(program: &str) -> Command {
    let mut c = outside::command(program, ENGLISH);
    c.stdin(Stdio::null())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped());
    c
}
/// The network locations mounted now, as `gio mount -l` lists them, each
/// with the folder it's browsed at.
pub fn shares(program: &str) -> Vec<Share> {
    let Ok(out) = gio(program).args(["mount", "-l"]).output() else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|line| {
            let rest = line.strip_prefix("Mount(")?;
            let (_, rest) = rest.split_once("): ")?;
            let (name, uri) = rest.rsplit_once(" -> ")?;
            let scheme = uri.split_once("://")?.0;
            (scheme != "file" && SCHEMES.contains(&scheme))
                .then(|| (name.to_owned(), uri.to_owned()))
        })
        .filter_map(|(name, uri)| {
            let path = local_path(program, &uri)?;
            Some(Share { name, uri, path })
        })
        .collect()
}
/// A phone or camera GVfs offers: an iPhone through `afc` (its apps'
/// documents) and `gphoto2` (its photos), an Android phone through `mtp`,
/// a camera through `gphoto2`. None of these is a disk, so UDisks never
/// lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// What GVfs calls it: "iPhone", "Documents on iPhone".
    pub name: String,
    /// Where it's mounted from: `afc://…`, `gphoto2://…`, `mtp://…`.
    pub uri: String,
    /// Where it's browsed, once mounted.
    pub path: Option<PathBuf>,
    /// Whether it's offered as a camera (its photos) rather than a phone.
    pub camera: bool,
    /// The folder in it that opens: an iPhone's photos are in `DCIM`.
    pub folder: Option<&'static str>,
}
impl Device {
    /// Where it opens, once mounted: its folder ([`Device::folder`]) in it.
    pub fn opens_at(&self) -> Option<PathBuf> {
        let path = self.path.as_ref()?;
        Some(match self.folder {
            Some(folder) => path.join(folder),
            None => path.clone(),
        })
    }
}
/// Where the phones and cameras found last are kept, so the next start
/// shows them at once rather than after asking GVfs (about a second).
fn remembered_file() -> Option<PathBuf> {
    Some(jellyfiche_core::dirs::cache_dir()?.join("jellyfiche/devices"))
}
/// The phones and cameras found last that are still mounted (their folder
/// is still there): shown while GVfs is asked again.
pub fn remembered_devices() -> Vec<Device> {
    let Some(text) = remembered_file().and_then(|file| std::fs::read_to_string(file).ok()) else {
        return Vec::new();
    };
    parse_remembered(&text)
        .into_iter()
        .filter(|d| d.path.as_deref().is_some_and(is_listed))
        .collect()
}
/// Whether GVfs has `path` among what's mounted. Asked of the folder it's in:
/// a phone that doesn't answer would hold up whoever asks about its own.
fn is_listed(path: &Path) -> bool {
    let all = path.parent().and_then(|all| std::fs::read_dir(all).ok());
    all.is_some_and(|mut all| {
        all.any(|one| one.is_ok_and(|one| Some(&*one.file_name()) == path.file_name()))
    })
}
/// Keeps the mounted ones of `devices` for the next start.
pub fn remember_devices(devices: &[Device]) {
    let Some(file) = remembered_file() else {
        return;
    };
    let text: String = devices
        .iter()
        .filter_map(|d| {
            let path = d.path.as_ref()?.to_str()?;
            Some(format!(
                "{}\t{}\t{}\t{}\t{}\n",
                d.name,
                d.uri,
                path,
                if d.camera { "camera" } else { "phone" },
                d.folder.unwrap_or("")
            ))
        })
        .collect();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, text);
}
/// The devices in a remembered list's `text`, as [`remember_devices`]
/// writes it: one a line, its name, address, folder, kind and the folder
/// it opens at, between tabs.
fn parse_remembered(text: &str) -> Vec<Device> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split('\t');
            let (name, uri, path, kind, folder) = (
                parts.next()?,
                parts.next()?,
                parts.next()?,
                parts.next()?,
                parts.next()?,
            );
            Some(Device {
                name: name.to_owned(),
                uri: uri.to_owned(),
                path: Some(PathBuf::from(path)),
                camera: kind == "camera",
                folder: (folder == "DCIM").then_some("DCIM"),
            })
        })
        .collect()
}
/// The phones and cameras plugged in now, mounted or not, as `gio mount
/// -li` lists them.
pub fn devices(program: &str) -> Vec<Device> {
    let Ok(out) = gio(program).args(["mount", "-li"]).output() else {
        return Vec::new();
    };
    iphone_photos(listed_devices(&String::from_utf8_lossy(&out.stdout)))
        .into_iter()
        .map(|(name, uri, mounted, camera, folder)| Device {
            // Its photos aren't a volume of GVfs's: asked where they're
            // browsed, which only a mounted location answers.
            path: if mounted || folder.is_some() {
                local_path(program, &uri)
            } else {
                None
            },
            name,
            uri,
            camera,
            folder,
        })
        .collect()
}
/// An iPhone's photos from its own storage rather than as a camera: GNOME
/// offers them through `gphoto2`, where an iPhone lists only part of its
/// library (189 of 1,402 photos on one, none of this year's), sends
/// nothing until it has sent a whole file, and never sends a Live Photo's
/// clip (GVfs waits 30 seconds, every other fetch behind it). Its `afc`
/// storage has them all in `DCIM`, read in parts. So where a phone's
/// documents (`afc://<id>:3/`) show it's an iPhone, its camera entry is
/// replaced by its storage, opening at `DCIM`, named as the phone.
fn iphone_photos(
    listed: Vec<(String, String, bool, bool)>,
) -> Vec<(String, String, bool, bool, Option<&'static str>)> {
    let phones: Vec<(String, String)> = listed
        .iter()
        .filter_map(|(name, uri, ..)| {
            let id = uri.strip_prefix("afc://")?.strip_suffix(":3/")?;
            let phone = name.strip_prefix("Documents on ").unwrap_or("iPhone");
            Some((id.to_owned(), phone.to_owned()))
        })
        .collect();
    let mut devices = Vec::new();
    for (name, uri, mounted, camera) in listed {
        // The camera entry of a phone whose storage is shown instead.
        let replaced = uri.starts_with("gphoto2://")
            && phones
                .iter()
                .any(|(id, _)| uri.contains(&id.replace('-', "")));
        if replaced {
            continue;
        }
        if let Some((id, phone)) = phones
            .iter()
            .find(|(id, _)| uri == format!("afc://{id}:3/"))
        {
            devices.push((
                phone.clone(),
                format!("afc://{id}/"),
                false,
                false,
                Some("DCIM"),
            ));
        }
        devices.push((name, uri, mounted, camera, None));
    }
    devices
}
/// The volumes in `gio mount -li`'s `listing` that GVfs's phone and camera
/// monitors offer: each one's name, address, whether it's mounted, and
/// whether it's a camera.
fn listed_devices(listing: &str) -> Vec<(String, String, bool, bool)> {
    struct Volume {
        indent: usize,
        name: String,
        monitor: Option<String>,
        root: Option<String>,
        mounted: bool,
    }
    let mut volumes: Vec<Volume> = Vec::new();
    let mut open = false;
    for line in listing.lines() {
        let indent = line.len() - line.trim_start().len();
        let text = line.trim();
        if let Some(rest) = text.strip_prefix("Volume(")
            && let Some((_, name)) = rest.split_once("): ")
        {
            volumes.push(Volume {
                indent,
                name: name.to_owned(),
                monitor: None,
                root: None,
                mounted: false,
            });
            open = true;
            continue;
        }
        let Some(volume) = volumes.last_mut().filter(|v| open && indent > v.indent) else {
            open = false;
            continue;
        };
        if let Some(kind) = text.strip_prefix("Type: GProxyVolume (") {
            volume.monitor = Some(kind.trim_end_matches(')').to_owned());
        } else if let Some(root) = text.strip_prefix("activation_root=") {
            volume.root = Some(root.to_owned());
        } else if text.starts_with("Mount(") {
            volume.mounted = true;
        }
    }
    volumes
        .into_iter()
        .filter_map(|v| {
            let camera = match v.monitor.as_deref()? {
                "GProxyVolumeMonitorGPhoto2" => true,
                "GProxyVolumeMonitorAfc" | "GProxyVolumeMonitorMTP" => false,
                _ => return None,
            };
            Some((v.name, v.root?, v.mounted, camera))
        })
        .collect()
}
/// The names GVfs shows for the folders in `uri`, where they differ from
/// the folders' own: on an iPhone's "Documents", each app's folder is its
/// bundle id ("com.spotify.client") and its name is the app's ("Spotify").
pub fn display_names(program: &str, uri: &str) -> Vec<(std::ffi::OsString, String)> {
    let Ok(out) = gio(program)
        .args(["list", "-a", "standard::display-name", "--", uri])
        .output()
    else {
        return Vec::new();
    };
    listed_display_names(&String::from_utf8_lossy(&out.stdout))
}
/// `gio list -a standard::display-name`'s `listing` (each line its name,
/// size, type, then the name shown), as the names that differ. Only that
/// one attribute is asked for, so the rest of the line is the name, spaces
/// and all.
fn listed_display_names(listing: &str) -> Vec<(std::ffi::OsString, String)> {
    listing
        .lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once('\t')?;
            let (_, shown) = rest.split_once("standard::display-name=")?;
            let shown = shown.trim();
            (!shown.is_empty() && shown != name).then(|| (name.into(), shown.to_owned()))
        })
        .collect()
}
/// The folder GVfs shows `uri` at, once it's mounted.
pub fn local_path(program: &str, uri: &str) -> Option<PathBuf> {
    let out = gio(program).args(["info", "--", uri]).output().ok()?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .find_map(|l| l.strip_prefix("local path: "))
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}
/// Mounts `uri` and finds where it's browsed. A server that asks who is
/// connecting is answered from `login`, or, without one, reported as
/// needing it; the password goes to `gio` on its input, never its
/// arguments.
pub fn mount(
    program: &str,
    uri: &str,
    login: Option<&Login>,
    choice: Option<&Choice>,
) -> io::Result<Mounted> {
    let uri = normalise(uri);
    let mut child = gio(program)
        .args(["mount", "--", &uri])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut stdin = child.stdin.take();
    let mut stdout = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let mut stderr = child.stderr.take().ok_or(io::ErrorKind::BrokenPipe)?;
    // Prompts end without a newline: read them as they come.
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 256];
        while let Ok(n) = stdout.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut pending = String::new();
    let mut asked = 0;
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(bytes) => pending.push_str(&String::from_utf8_lossy(&bytes)),
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        let prompt = pending.trim_end();
        let answer = if prompt.ends_with(':') {
            let last = prompt.lines().last().unwrap_or_default();
            if last.starts_with("User") {
                Some(login.map(|l| l.user.clone()))
            } else if last.starts_with("Domain") {
                // Its default, in brackets, is the usual answer.
                Some(Some(String::new()))
            } else if last.starts_with("Password") {
                Some(login.map(|l| l.password.clone()))
            } else if last.starts_with("Choice") {
                let mut text = Vec::new();
                let mut choices = Vec::new();
                for line in prompt.lines() {
                    match line.strip_prefix('[').and_then(|l| l.split_once("] ")) {
                        Some((n, label)) if n.parse::<usize>().is_ok() => {
                            choices.push(label.to_owned())
                        }
                        _ if !line.starts_with("Choice") => text.push(line.trim()),
                        _ => {}
                    }
                }
                let question = text.join(" ").trim().to_owned();
                // Only what was asked is answered: another key than the one
                // that was shown is another question.
                match choice.filter(|choice| choice.question == question) {
                    Some(choice) => Some(Some(choice.chosen.to_string())),
                    None => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Ok(Mounted::Question(question, choices));
                    }
                }
            } else {
                None
            }
        } else {
            None
        };
        if let Some(answer) = answer {
            pending.clear();
            asked += 1;
            // Without a login, or asked again after giving one (it was
            // refused), the person has to say who they are.
            let Some(answer) = answer.filter(|_| asked <= 3) else {
                let _ = child.kill();
                let _ = child.wait();
                return Ok(Mounted::NeedsLogin);
            };
            // It may have given up meanwhile: why, it's said on its way out.
            if let Some(input) = stdin.as_mut() {
                let _ = writeln!(input, "{answer}").and_then(|()| input.flush());
            }
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "The server didn't answer",
            ));
        }
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }
    }
    drop(stdin);
    let status = child.wait()?;
    let errors = errors.join().unwrap_or_default();
    // Already mounted is as good as mounted now.
    if !status.success() && !errors.contains("already mounted") {
        let reason = errors
            .lines()
            .map(|l| l.trim_start_matches("gio: ").trim())
            .rfind(|l| !l.is_empty())
            .map(|l| l.rsplit_once(": ").map_or(l, |(_, r)| r).to_owned())
            .unwrap_or_else(|| "Couldn't connect".into());
        return Err(io::Error::other(reason));
    }
    local_path(program, &uri)
        .map(Mounted::At)
        .ok_or_else(|| io::Error::other("Connected, but its files can't be browsed"))
}
/// Disconnects from `uri`.
pub fn unmount(program: &str, uri: &str) -> io::Result<()> {
    let out = gio(program).args(["mount", "-u", "--", uri]).output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(io::Error::other(
            String::from_utf8_lossy(&out.stderr)
                .trim()
                .trim_start_matches("gio: ")
                .to_owned(),
        ))
    }
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    /// A stand-in for gio: `mount` asks for a password and accepts only
    /// "secret"; `info` reports a folder; `mount -l` lists one share.
    pub(crate) fn fake_gio(dir: &std::path::Path) -> String {
        let browse = dir.join("browse");
        std::fs::create_dir_all(&browse).unwrap();
        let log = dir.join("args");
        let script = format!(
            r#"#!/bin/sh
printf '%s\n' "$@" >> {log}
case "$1" in
  mount)
    if [ "$2" = "-l" ]; then
      echo "Drive(0): Disk"
      echo "Mount(0): disk -> file:///run/media/disk"
      echo "Mount(1): photos on nas -> smb://nas/photos/"
      exit 0
    fi
    if [ "$2" = "-u" ]; then exit 0; fi
    if [ "$3" = "sftp://new-host/" ]; then
      printf "The identity of new-host is unknown.\n[0] Log In Anyway\n[1] Cancel Login\nChoice: "
      read choice
      [ "$choice" = 0 ] && exit 0
      echo "gio: sftp://new-host/: Login cancelled" >&2
      exit 2
    fi
    printf 'Password required for share photos on nas\nUser [me]: '
    read user
    printf 'Domain [WORKGROUP]: '
    read domain
    printf 'Password: '
    read password
    [ "$password" = secret ] && exit 0
    echo "gio: smb://nas/photos/: Permission denied" >&2
    exit 2 ;;
  info)
    echo "display name: photos on nas"
    echo "local path: {browse}"
    exit 0 ;;
esac
exit 1
"#,
            log = log.display(),
            browse = browse.display()
        );
        let fake = dir.join("gio");
        std::fs::write(&fake, script).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
        fake.to_string_lossy().into_owned()
    }
    /// Runs `f`, retrying while another test's fork holds the stand-in
    /// open for writing ("text file busy").
    fn settled<T>(mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
        for _ in 0..50 {
            match f() {
                Err(e) if e.raw_os_error() == Some(26) => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                other => return other,
            }
        }
        f()
    }
    #[test]
    fn a_password_is_taken_out_of_an_address() {
        let (uri, login) = without_password("smb://me:p%40ss:1@nas/photos/a@b");
        assert_eq!(uri, "smb://me@nas/photos/a@b");
        let login = login.unwrap();
        assert_eq!((&*login.user, &*login.password), ("me", "p@ss:1"));
        for plain in ["smb://nas/a:b@c", "sftp://me@host:22/", "nas"] {
            assert_eq!(without_password(plain), (plain.to_owned(), None));
        }
    }
    #[test]
    fn gio_answers_in_english() {
        let gio = gio("gio");
        let set: std::collections::HashMap<_, _> = gio.get_envs().collect();
        assert_eq!(
            set["LC_ALL".as_ref() as &std::ffi::OsStr],
            Some("C.UTF-8".as_ref())
        );
        assert_eq!(
            set["LANGUAGE".as_ref() as &std::ffi::OsStr],
            Some("".as_ref())
        );
    }
    #[test]
    fn a_phone_is_looked_for_among_those_mounted() {
        let all = tempfile::tempdir().unwrap();
        std::fs::create_dir(all.path().join("afc:host=1")).unwrap();
        assert!(is_listed(&all.path().join("afc:host=1")));
        assert!(!is_listed(&all.path().join("afc:host=2")));
        assert!(!is_listed(&all.path().join("gone/afc:host=1")));
    }
    #[test]
    fn addresses_are_recognised() {
        assert!(is_address("smb://nas/photos"));
        assert!(is_address("sftp://me@host"));
        assert!(is_address("ssh://host/home"));
        assert!(!is_address("smb://"));
        assert!(!is_address("/home/me"));
        assert!(!is_address("http://example.com"));
        assert_eq!(normalise(" ssh://host/x "), "sftp://host/x");
    }
    #[test]
    fn a_login_is_asked_for_then_answered_on_input() {
        let d = tempfile::tempdir().unwrap();
        let gio = fake_gio(d.path());
        // No login yet: the server's question comes back.
        assert_eq!(
            settled(|| mount(&gio, "smb://nas/photos", None, None)).unwrap(),
            Mounted::NeedsLogin
        );
        // A wrong password is refused with the server's reason.
        let wrong = Login {
            user: "me".into(),
            password: "guess".into(),
        };
        let error = settled(|| mount(&gio, "smb://nas/photos", Some(&wrong), None)).unwrap_err();
        assert_eq!(error.to_string(), "Permission denied");
        // The right one mounts it, and it's browsed where GVfs shows it.
        let right = Login {
            user: "me".into(),
            password: "secret".into(),
        };
        assert_eq!(
            settled(|| mount(&gio, "smb://nas/photos", Some(&right), None)).unwrap(),
            Mounted::At(d.path().join("browse"))
        );
        // The password never appears among gio's arguments.
        let args = std::fs::read_to_string(d.path().join("args")).unwrap();
        assert!(!args.contains("secret"));
    }
    #[test]
    fn mounted_shares_are_listed_without_local_drives() {
        let d = tempfile::tempdir().unwrap();
        let gio = fake_gio(d.path());
        let mut list = Vec::new();
        for _ in 0..50 {
            list = shares(&gio);
            if !list.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            list,
            [Share {
                name: "photos on nas".into(),
                uri: "smb://nas/photos/".into(),
                path: d.path().join("browse"),
            }]
        );
        settled(|| unmount(&gio, "smb://nas/photos/")).unwrap();
    }
    #[test]
    fn phones_and_cameras_are_found_among_gvfs_volumes() {
        // As GNOME lists a plugged-in, trusted iPhone beside a USB drive.
        let listing = "\
Drive(0): Samsung SSD
  Type: GProxyDrive (GProxyVolumeMonitorUDisks2)
  Volume(0): Backup
    Type: GProxyVolume (GProxyVolumeMonitorUDisks2)
    activation_root=file:///run/media/me/Backup
Volume(0): Documents on iPhone
  Type: GProxyVolume (GProxyVolumeMonitorAfc)
  ids:
   uuid: '00008130-001058E82140001C'
  activation_root=afc://00008130-001058E82140001C:3/
  can_mount=1
Volume(1): iPhone
  Type: GProxyVolume (GProxyVolumeMonitorGPhoto2)
  activation_root=gphoto2://Apple_Inc._iPhone_00008130001058E82140001C/
  Mount(0): iPhone -> gphoto2://Apple_Inc._iPhone_00008130001058E82140001C/
    Type: GProxyShadowMount (GProxyVolumeMonitorGPhoto2)
Volume(2): Pixel 8
  Type: GProxyVolume (GProxyVolumeMonitorMTP)
  activation_root=mtp://Google_Pixel_8_3A051FDJH001/
Mount(2): iPhone -> gphoto2://Apple_Inc._iPhone_00008130001058E82140001C/
  Type: GDaemonMount
";
        assert_eq!(
            listed_devices(listing),
            [
                (
                    "Documents on iPhone".into(),
                    "afc://00008130-001058E82140001C:3/".into(),
                    false,
                    false
                ),
                (
                    "iPhone".into(),
                    "gphoto2://Apple_Inc._iPhone_00008130001058E82140001C/".into(),
                    true,
                    true
                ),
                (
                    "Pixel 8".into(),
                    "mtp://Google_Pixel_8_3A051FDJH001/".into(),
                    false,
                    false
                ),
            ]
        );
        assert!(listed_devices("").is_empty());
    }
    #[test]
    fn an_iphones_photos_open_from_its_storage_not_its_camera() {
        let listed = vec![
            (
                "Documents on Sam's iPhone".to_owned(),
                "afc://00008130-001058E82140001C:3/".to_owned(),
                true,
                false,
            ),
            (
                "iPhone".to_owned(),
                "gphoto2://Apple_Inc._iPhone_00008130001058E82140001C/".to_owned(),
                true,
                true,
            ),
            (
                "Pixel 8".to_owned(),
                "mtp://Google_Pixel_8_3A051FDJH001/".to_owned(),
                false,
                false,
            ),
        ];
        assert_eq!(
            iphone_photos(listed),
            [
                (
                    "Sam's iPhone".to_owned(),
                    "afc://00008130-001058E82140001C/".to_owned(),
                    false,
                    false,
                    Some("DCIM")
                ),
                (
                    "Documents on Sam's iPhone".to_owned(),
                    "afc://00008130-001058E82140001C:3/".to_owned(),
                    true,
                    false,
                    None
                ),
                (
                    "Pixel 8".to_owned(),
                    "mtp://Google_Pixel_8_3A051FDJH001/".to_owned(),
                    false,
                    false,
                    None
                ),
            ]
        );
    }
    #[test]
    fn found_devices_are_kept_for_the_next_start() {
        let phone = Device {
            name: "Sam's iPhone".into(),
            uri: "afc://00008130-001058E82140001C/".into(),
            path: Some("/run/user/1000/gvfs/afc:host=00008130-001058E82140001C".into()),
            camera: false,
            folder: Some("DCIM"),
        };
        let line = format!(
            "{}\t{}\t{}\tphone\tDCIM\n",
            phone.name,
            phone.uri,
            phone.path.as_ref().unwrap().display()
        );
        assert_eq!(parse_remembered(&line), [phone]);
        assert!(parse_remembered("half a line\n").is_empty());
    }
    #[test]
    fn an_iphones_app_folders_are_named_as_its_apps() {
        let listing = "com.spotify.client\t0\t(directory)\tstandard::display-name=Spotify\n\
ca.fizz-myaccount.tv\t0\t(directory)\tstandard::display-name=My Fizz\n\
Notes\t0\t(directory)\tstandard::display-name=Notes\n";
        assert_eq!(
            listed_display_names(listing),
            [
                ("com.spotify.client".into(), "Spotify".to_owned()),
                ("ca.fizz-myaccount.tv".into(), "My Fizz".to_owned()),
            ]
        );
    }
    #[test]
    fn questions_go_to_the_person() {
        let d = tempfile::tempdir().unwrap();
        let gio = fake_gio(d.path());
        assert_eq!(
            settled(|| mount(&gio, "sftp://new-host/", None, None)).unwrap(),
            Mounted::Question(
                "The identity of new-host is unknown.".into(),
                vec!["Log In Anyway".into(), "Cancel Login".into()]
            )
        );
        let answer = |question: &str, chosen| Choice {
            question: question.into(),
            chosen,
        };
        let shown = "The identity of new-host is unknown.";
        let no = answer(shown, 1);
        assert!(settled(|| mount(&gio, "sftp://new-host/", None, Some(&no))).is_err());
        // An answer to something else isn't one to this.
        let other = answer("The identity of old-host is unknown.", 0);
        let asked = settled(|| mount(&gio, "sftp://new-host/", None, Some(&other))).unwrap();
        assert!(matches!(asked, Mounted::Question(text, _) if text == shown));
        let yes = answer(shown, 0);
        assert_eq!(
            settled(|| mount(&gio, "sftp://new-host/", None, Some(&yes))).unwrap(),
            Mounted::At(d.path().join("browse"))
        );
    }
}
