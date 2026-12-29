pub use jellyfiche_core::linux::fd_path;
use jellyfiche_core::outside;
use std::{
    fs::File,
    io,
    os::fd::AsRawFd,
    path::{Path, PathBuf},
};
fn open_target(path: &Path, inode: u64) -> io::Result<File> {
    use rustix::fs::{Mode, OFlags, open};
    use std::os::unix::fs::MetadataExt;
    let flags = OFlags::PATH | OFlags::CLOEXEC;
    let entry = File::from(open(path, flags | OFlags::NOFOLLOW, Mode::empty())?);
    let metadata = entry.metadata()?;
    if !jellyfiche_core::catalog::listed_inode_matches(path, inode, metadata.ino()) {
        return Err(io::Error::other("The selected item changed. Try again."));
    }
    let pin = if metadata.is_symlink() {
        let target = File::from(open(path, flags, Mode::empty())?);
        let current = std::fs::symlink_metadata(path)?;
        if current.dev() != metadata.dev()
            || !jellyfiche_core::catalog::listed_inode_matches(path, inode, current.ino())
        {
            return Err(io::Error::other("The selected link changed."));
        }
        target
    } else {
        entry
    };
    if !pin.metadata()?.is_file() {
        return Err(io::Error::other("Open requires a regular file"));
    }
    File::open(fd_path(&pin))
}
fn executable(file: &File) -> io::Result<bool> {
    use std::os::unix::{fs::FileExt, fs::MetadataExt};
    if file.metadata()?.mode() & 0o111 == 0 {
        return Ok(false);
    }
    let mut magic = [0; 4];
    let n = file.read_at(&mut magic, 0)?;
    Ok((n == 4 && magic == *b"\x7fELF") || (n >= 2 && magic[..2] == *b"#!"))
}

fn folder_of(path: &Path) -> &Path {
    path.parent().unwrap_or(Path::new("/"))
}
#[allow(unsafe_code)]
fn spawn_executable(file: File, path: &Path) -> io::Result<std::process::Child> {
    use std::os::unix::process::CommandExt;
    if outside::sandboxed() {
        // By its path: a program of the computer's can't be started from a
        // file opened in here.
        return outside::app(outside::shown(path).as_ref(), folder_of(path))
            .stdin(std::process::Stdio::null())
            .spawn();
    }
    let fd = file.as_raw_fd();
    let mut command = std::process::Command::new(fd_path(&file));
    command
        .arg0(path)
        .current_dir(folder_of(path))
        // Jellyfiche's own startup tokens are spent; a child must not reuse them.
        .env_remove("XDG_ACTIVATION_TOKEN")
        .env_remove("DESKTOP_STARTUP_ID")
        .stdin(std::process::Stdio::null());
    // The only pre-exec operation is async-signal-safe fcntl. Keep the pinned
    // executable descriptor through exec so shebang interpreters can read it.
    // This changes the forked child's flags, not the parent's descriptor.
    unsafe {
        command.pre_exec(move || {
            if libc::fcntl(fd, libc::F_SETFD, 0) == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    command.spawn()
}

/// Terminals in order of preference, each with the options that make it
/// start in a folder. `xdg-terminal-exec` and `xterm` use the working
/// directory they are started in.
const TERMINALS: &[(&str, &[&str])] = &[
    ("xdg-terminal-exec", &[]),
    ("ptyxis", &["--new-window", "--working-directory"]),
    ("kgx", &["--working-directory"]),
    ("gnome-terminal", &["--working-directory"]),
    ("konsole", &["--workdir"]),
    ("xfce4-terminal", &["--working-directory"]),
    ("tilix", &["--working-directory"]),
    ("alacritty", &["--working-directory"]),
    ("kitty", &["--directory"]),
    ("foot", &["--working-directory"]),
    ("wezterm", &["start", "--cwd"]),
    ("xterm", &[]),
];
fn on_path(name: &str) -> Option<PathBuf> {
    if outside::sandboxed() {
        // The computer's own programs, not the sandbox's.
        let found = outside::command("sh", &[])
            .args(["-c", "command -v \"$1\"", "sh", name])
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .ok()?;
        return found.status.success().then(|| name.into());
    }
    use std::os::unix::fs::PermissionsExt;
    std::env::split_paths(&std::env::var_os("PATH")?)
        .map(|dir| dir.join(name))
        .find(|p| {
            p.metadata()
                .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        })
}
/// Opens the first installed terminal in `dir`.
pub fn open_terminal(dir: &Path) -> io::Result<()> {
    if !dir.is_dir() {
        return Err(io::Error::other("That folder no longer exists"));
    }
    for (name, options) in TERMINALS {
        let Some(program) = on_path(name) else {
            continue;
        };
        let mut command = outside::app(program, dir);
        if !options.is_empty() {
            command.args(*options).arg(outside::shown(dir).as_ref());
        }
        let mut child = command
            .env_remove("XDG_ACTIVATION_TOKEN")
            .env_remove("DESKTOP_STARTUP_ID")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        return Ok(());
    }
    Err(io::Error::other("No terminal app is installed"))
}
/// Opens `path` with the desktop's default app for its type, as GNOME's
/// Files does: the one chosen in Settings → Default Apps, which GIO reads
/// from mimeapps.list. False when there is none, or no `program` to ask.
fn open_with_default(program: &str, path: &Path) -> bool {
    outside::command(program, &[])
        .arg("open")
        .arg("--")
        .arg(outside::shown(path).as_ref())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub enum Launch {
    Opened,
    Cancelled,
    Program(File),
}

/// Run only the file held while its confirmation was on screen.
pub fn run_program(file: &File, path: &Path) -> io::Result<()> {
    let mut child = spawn_executable(file.try_clone()?, path)?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

pub async fn launch(path: &Path, inode: u64, choose: bool) -> io::Result<Launch> {
    let file = open_target(path, inode)?;
    let may_run = path
        .file_name()
        .is_some_and(jellyfiche_core::file_types::may_run);
    if !choose && may_run && executable(&file)? {
        return Ok(Launch::Program(file));
    }
    // The file checked as the one chosen, it opens in the default app. The
    // portal, made for sandboxed apps, may ask instead of using it; it is
    // what Open With uses, and what opens a file with no default app.
    // Test builds never start a real app this way.
    if !choose && !cfg!(test) && open_with_default("gio", path) {
        return Ok(Launch::Opened);
    }
    portal_answer(
        ashpd::desktop::open_uri::OpenFileRequest::default()
            .ask(choose)
            .writeable(false)
            .send_file(&file)
            .await
            .and_then(|request| request.response()),
    )
    .map(|opened| {
        if opened {
            Launch::Opened
        } else {
            Launch::Cancelled
        }
    })
}

/// The portal's answer: cancelled, as when its app chooser is closed, is the
/// user's own choice, not a failure to report.
fn portal_answer(answer: Result<(), ashpd::Error>) -> io::Result<bool> {
    use ashpd::desktop::ResponseError;
    match answer {
        Ok(()) => Ok(true),
        Err(ashpd::Error::Response(ResponseError::Cancelled)) => Ok(false),
        Err(err) => Err(io::Error::other(err)),
    }
}

/// Runs `gsettings` with `args` and gives what it printed, or None if it
/// isn't there or failed. Tests never touch the desktop's settings.
pub fn gsettings(args: &[&str]) -> Option<String> {
    if cfg!(test) {
        return None;
    }
    let out = outside::command("gsettings", &[])
        .args(args)
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}
#[cfg(test)]
mod tests {
    use super::open_target;
    #[test]
    fn a_cancelled_portal_is_not_an_error() {
        use super::portal_answer;
        use ashpd::desktop::ResponseError;
        assert!(portal_answer(Ok(())).unwrap());
        assert!(!portal_answer(Err(ashpd::Error::Response(ResponseError::Cancelled))).unwrap());
        assert!(portal_answer(Err(ashpd::Error::Response(ResponseError::Other))).is_err());
    }
    use std::{
        fs,
        os::unix::fs::{MetadataExt, symlink},
    };
    #[test]
    fn executable_launch_is_explicit_and_does_not_interpret_filenames() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("script ; touch unexpected");
        fs::write(&path, b"#!/bin/sh\nprintf done > result\n").unwrap();
        let inode = fs::metadata(&path).unwrap().ino();
        assert!(!super::executable(&open_target(&path, inode).unwrap()).unwrap());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        let pending = futures_lite::future::block_on(super::launch(&path, inode, false)).unwrap();
        let super::Launch::Program(file) = pending else {
            panic!("a program must wait for confirmation");
        };
        assert!(!dir.path().join("result").exists());
        assert!(super::executable(&file).unwrap());
        assert!(
            super::spawn_executable(file, &path)
                .unwrap()
                .wait()
                .unwrap()
                .success()
        );
        assert_eq!(fs::read(dir.path().join("result")).unwrap(), b"done");
        assert!(!dir.path().join("unexpected").exists());
        fs::write(&path, b"[Desktop Entry]\nExec=anything").unwrap();
        assert!(!super::executable(&open_target(&path, inode).unwrap()).unwrap());
    }
    #[test]
    fn what_looks_like_a_document_is_never_run() {
        use jellyfiche_core::file_types::may_run;
        let may = |name: &str| may_run(name.as_ref());
        for name in [
            "Invoice.pdf",
            "photo.JPG",
            "song.mp3",
            "film.mkv",
            "a.docx",
            "a.zip",
            "a.tar.gz",
            "page.html",
            "sheet.xlsm",
            "Invoice.pdf ",
            "Invoice.pdf. .",
            "a.avif",
            "a.desktop.txt",
        ] {
            assert!(!may(name), "{name}");
        }
        for name in [
            "install",
            "run.sh",
            "tool.py",
            "Game.AppImage",
            "server.x86_64",
            "game-1.2",
            "a.run",
            "script ; touch unexpected",
        ] {
            assert!(may(name), "{name}");
        }
    }
    #[test]
    fn launch_pins_selected_file_and_refuses_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("file");
        fs::write(&path, b"first").unwrap();
        let ino = fs::metadata(&path).unwrap().ino();
        let file = open_target(&path, ino).unwrap();
        fs::rename(&path, dir.path().join("old")).unwrap();
        fs::write(&path, b"second").unwrap();
        assert!(open_target(&path, ino).is_err());
        assert_eq!(std::io::read_to_string(file).unwrap(), "first");
        let link = dir.path().join("link");
        symlink(&path, &link).unwrap();
        assert_eq!(
            std::io::read_to_string(
                open_target(&link, fs::symlink_metadata(&link).unwrap().ino()).unwrap()
            )
            .unwrap(),
            "second"
        );
    }
    #[test]
    fn files_open_in_the_default_app_through_gio() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        // A stand-in for gio that records how it was asked.
        let fake = dir.path().join("gio");
        let log = dir.path().join("log");
        fs::write(
            &fake,
            format!("#!/bin/sh\nprintf '%s\\n' \"$@\" > {}\n", log.display()),
        )
        .unwrap();
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o700)).unwrap();
        let photo = dir.path().join("-holiday.jpg");
        fs::write(&photo, b"x").unwrap();
        // Another test's process, forked while the stand-in was still open
        // for writing, can briefly keep it "text file busy"; try again.
        assert!((0..50).any(
            |_| super::open_with_default(fake.to_str().unwrap(), &photo) || {
                std::thread::sleep(std::time::Duration::from_millis(10));
                false
            }
        ));
        // Its name can't pass for an option.
        assert_eq!(
            fs::read_to_string(&log).unwrap(),
            format!("open\n--\n{}\n", photo.display())
        );
        // Without GIO, or with no default app, it falls back.
        assert!(!super::open_with_default("/nonexistent/gio", &photo));
        let failing = dir.path().join("no-app");
        fs::write(&failing, "#!/bin/sh\nexit 1\n").unwrap();
        fs::set_permissions(&failing, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(!super::open_with_default(failing.to_str().unwrap(), &photo));
    }
}
