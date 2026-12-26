//! Desktop storage: external drives from UDisks2, and mounting, unlocking
//! and ejecting them; disk images attached and mounted as drives.
//! Authorization is UDisks' and polkit's to decide.
use futures_lite::StreamExt;
use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    os::unix::ffi::OsStrExt,
    path::PathBuf,
    time::Duration,
};
use zbus::{
    Connection, MatchRule, MessageStream,
    fdo::{ManagedObjects, ObjectManagerProxy},
    zvariant::{ObjectPath, OwnedValue},
};
const ROOT: &str = "/org/freedesktop/UDisks2";
const SERVICE: &str = "org.freedesktop.UDisks2";
const BLOCK: &str = "org.freedesktop.UDisks2.Block";
const FS: &str = "org.freedesktop.UDisks2.Filesystem";
const DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const ENCRYPTED: &str = "org.freedesktop.UDisks2.Encrypted";
const LOOP: &str = "org.freedesktop.UDisks2.Loop";
const PARTITION: &str = "org.freedesktop.UDisks2.Partition";
const MANAGER: &str = "/org/freedesktop/UDisks2/Manager";
const MANAGER_INTERFACE: &str = "org.freedesktop.UDisks2.Manager";
type Props = HashMap<String, OwnedValue>;
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Volume {
    pub id: String,
    pub name: String,
    pub mount: Option<PathBuf>,
    pub state: &'static str,
    /// The UDisks drive object, which ejecting powers off.
    pub drive: String,
    /// Encrypted and still locked: opening it asks for the passphrase.
    pub locked: bool,
    /// What it is, as its icon: a disc, a USB stick, an SD card, a disk
    /// image or a hard drive.
    pub icon: &'static str,
    /// On an internal disk: it unmounts rather than ejects, alone, as the
    /// disk can't be removed.
    pub internal: bool,
    /// The operating system installed on it, if one is.
    pub system: Option<System>,
}
fn string<'a>(p: &'a Props, key: &str) -> &'a str {
    p.get(key)
        .and_then(|v| <&str>::try_from(v).ok())
        .unwrap_or("")
}
fn path<'a>(p: &'a Props, key: &str) -> Option<&'a str> {
    p.get(key)
        .and_then(|v| <&ObjectPath>::try_from(v).ok())
        .map(|p| p.as_str())
}
/// The icon for a drive of this kind: a disc, an SD card, a USB stick (media
/// the drive itself can lose, as a thumb drive's), a solid-state drive (fixed
/// media that doesn't spin, as a portable SSD's), or a hard drive. UDisks
/// calls every drive on USB removable, so that says nothing here.
fn drive_icon(drive: &Props) -> &'static str {
    let flag = |key: &str| drive.get(key).and_then(|v| bool::try_from(v).ok()) == Some(true);
    let media: Vec<String> = drive
        .get("MediaCompatibility")
        .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())
        .unwrap_or_default();
    let media_is = |kind: &str| {
        string(drive, "Media").starts_with(kind) || media.iter().any(|m| m.starts_with(kind))
    };
    if flag("Optical") || media_is("optical") {
        "disc"
    } else if string(drive, "ConnectionBus") == "sdio"
        || media_is("flash_sd")
        || media_is("flash_mmc")
    {
        "sd-card"
    } else if string(drive, "ConnectionBus") == "usb" && flag("MediaRemovable") {
        "usb-stick"
    } else if drive
        .get("RotationRate")
        .and_then(|v| i32::try_from(v).ok())
        == Some(0)
    {
        "ssd"
    } else {
        "hard-drive"
    }
}
fn external(drive: &Props) -> bool {
    matches!(
        string(drive, "ConnectionBus"),
        "usb" | "ieee1394" | "thunderbolt"
    ) || ["Removable", "MediaRemovable"]
        .iter()
        .any(|key| drive.get(*key).and_then(|v| bool::try_from(v).ok()) == Some(true))
}
/// GPT partition types that mark a disk as holding Windows: its recovery
/// environment and the Microsoft reserved partition.
const WINDOWS_PARTITIONS: [&str; 2] = [
    "de94bba4-06d1-4d40-a16a-bfd50179d6ac",
    "e3c9e316-0b5c-4db8-817d-f92df00215ae",
];
/// GPT partition types for macOS: APFS, and HFS+ for older systems.
const MACOS_PARTITIONS: [&str; 2] = [
    "7c3457ef-0000-11aa-aa11-00306543ecac",
    "48465300-0000-11aa-aa11-00306543ecac",
];
/// GPT partition types for FreeBSD's UFS and ZFS.
const FREEBSD_PARTITIONS: [&str; 2] = [
    "516e7cb6-6ecf-11d6-8ff8-00022d09712b",
    "516e7cba-6ecf-11d6-8ff8-00022d09712b",
];
/// GPT partition types for OpenBSD, and for NetBSD's FFS.
const OPENBSD_PARTITION: &str = "824cc7a0-36a8-11e3-890a-952519ad3f61";
const NETBSD_PARTITION: &str = "49f48d5a-b10e-11dc-b99b-0019d1879648";
/// GPT partition types for a Linux system's root, by architecture.
const LINUX_ROOTS: [&str; 3] = [
    "4f68bce3-e8cd-4db1-96e7-fbcaf984b709",
    "b921b045-1df0-41c3-af44-4c6f280d3fae",
    "44479540-f297-41b2-9af7-d131d5f0458a",
];
/// An installed operating system, by family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum System {
    Windows,
    MacOs,
    /// With its distribution's name once mounted, and the distribution's
    /// icon when it is one with a logo here.
    Linux(Option<String>, Option<&'static str>),
    FreeBsd,
    OpenBsd,
    NetBsd,
}
impl System {
    /// Identify an installed system from files visible on a mounted volume.
    pub fn from_mount(mount: &std::path::Path) -> Option<Self> {
        if mount.join("Windows/System32").is_dir() {
            Some(Self::Windows)
        } else if mount.join("System/Library/CoreServices").is_dir() {
            Some(Self::MacOs)
        } else if mount.join("etc/os-release").is_file()
            || mount.join("usr/lib/os-release").is_file()
        {
            Some(distribution(mount))
        } else {
            None
        }
    }

    /// What an unlabelled volume holding it is called.
    pub fn name(&self) -> String {
        match self {
            Self::Windows => "Windows".into(),
            Self::MacOs => "macOS".into(),
            Self::Linux(name, _) => name.clone().unwrap_or_else(|| "Linux".into()),
            Self::FreeBsd => "FreeBSD".into(),
            Self::OpenBsd => "OpenBSD".into(),
            Self::NetBsd => "NetBSD".into(),
        }
    }
    /// Its icon: its logo; a distribution's own, or a penguin for any
    /// other Linux; a trident for the BSDs without one here.
    pub fn icon(&self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::MacOs => "apple",
            Self::Linux(_, distro) => distro.unwrap_or("linux"),
            Self::FreeBsd => "freebsd",
            Self::OpenBsd | Self::NetBsd => "bsd",
        }
    }
}
/// The icon of a distribution with a logo here, from its os-release ID or a
/// name in a volume's label: Ubuntu, Fedora, Arch, Debian, openSUSE (all its
/// editions) and Red Hat Enterprise Linux. Others take the penguin.
fn distro_icon(id: &str) -> Option<&'static str> {
    let id = id.to_ascii_lowercase();
    // A whole word, or one with its version run on ("rhel9", "ubuntu24").
    let word = |name: &str| {
        id.split(|c: char| !c.is_ascii_alphanumeric()).any(|part| {
            part.strip_prefix(name)
                .is_some_and(|rest| rest.chars().all(|c| c.is_ascii_digit()))
        })
    };
    if word("ubuntu") {
        Some("ubuntu")
    } else if word("fedora") {
        Some("fedora")
    } else if word("arch") || word("archlinux") {
        Some("archlinux")
    } else if word("debian") {
        Some("debian")
    } else if id.contains("opensuse") || word("suse") {
        Some("opensuse")
    } else if word("rhel") {
        Some("redhat")
    } else {
        None
    }
}
/// The start of a small file on a drive that may hold anything: not one that's
/// a link, which would lead to this computer's, or that never ends.
fn short_text(path: &std::path::Path) -> std::io::Result<String> {
    use rustix::fs::{Mode, OFlags, open};
    use std::io::Read;
    let flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
    let file = std::fs::File::from(open(path, flags, Mode::empty())?);
    if !file.metadata()?.is_file() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let mut text = Vec::new();
    file.take(64 << 10).read_to_end(&mut text)?;
    Ok(String::from_utf8_lossy(&text).into_owned())
}
/// A mounted system's distribution: its name and its icon, from os-release.
fn distribution(mount: &std::path::Path) -> System {
    let text = short_text(&mount.join("etc/os-release"))
        .or_else(|_| short_text(&mount.join("usr/lib/os-release")))
        .unwrap_or_default();
    let field = |key: &str| {
        text.lines()
            .find_map(|line| line.strip_prefix(key))
            .map(|v| v.trim_matches('"').trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    System::Linux(
        field("NAME="),
        field("ID=").as_deref().and_then(distro_icon),
    )
}
/// The operating system installed on volume `id`, if it holds one: Windows
/// (NTFS on a disk with Windows' recovery or reserved partition), macOS (APFS
/// or HFS+), FreeBSD and the other BSDs, Linux (a partition marked as a
/// system's root), all from the partition table with no mounting; or, once
/// mounted, what its files show.
fn installed_system(
    objects: &ManagedObjects,
    id: &str,
    interfaces: &HashMap<zbus::names::OwnedInterfaceName, Props>,
    mount: Option<&std::path::Path>,
) -> Option<System> {
    if let Some(system) = mount.and_then(System::from_mount) {
        return Some(system);
    }
    // A Linux filesystem whose label names its distribution, as installers
    // often label them ("fedora", "ubuntu").
    let block = interfaces.get(BLOCK);
    let linux_fs = block.is_some_and(|b| {
        matches!(
            string(b, "IdType"),
            "ext4" | "ext3" | "btrfs" | "xfs" | "f2fs"
        )
    });
    let labelled = block.and_then(|b| distro_icon(string(b, "IdLabel")));
    if linux_fs && labelled.is_some() {
        return Some(System::Linux(None, labelled));
    }
    let partition = interfaces.get(PARTITION)?;
    let kind = string(partition, "Type").to_ascii_lowercase();
    let kind = kind.as_str();
    if LINUX_ROOTS.contains(&kind) {
        return Some(System::Linux(None, None));
    }
    if MACOS_PARTITIONS.contains(&kind) {
        return Some(System::MacOs);
    }
    if FREEBSD_PARTITIONS.contains(&kind) {
        return Some(System::FreeBsd);
    }
    if kind == OPENBSD_PARTITION {
        return Some(System::OpenBsd);
    }
    if kind == NETBSD_PARTITION {
        return Some(System::NetBsd);
    }
    let ntfs = interfaces
        .get(BLOCK)
        .is_some_and(|b| string(b, "IdType") == "ntfs");
    let table = path(partition, "Table")?;
    let windows_disk = objects.iter().any(|(other, i)| {
        other.as_str() != id
            && i.get(PARTITION).is_some_and(|p| {
                path(p, "Table") == Some(table)
                    && WINDOWS_PARTITIONS.contains(&string(p, "Type").to_ascii_lowercase().as_str())
            })
    });
    (ntfs && windows_disk).then_some(System::Windows)
}
/// A volume's size as GNOME names unlabelled volumes: decimal units, whole
/// numbers from 10 up ("512 GB"), one decimal below ("2.5 TB").
pub fn volume_size(bytes: u64) -> String {
    let mut value = bytes as f64;
    let mut unit = "bytes";
    for next in ["kB", "MB", "GB", "TB", "PB"] {
        if value < 1000. {
            break;
        }
        value /= 1000.;
        unit = next;
    }
    if unit == "bytes" || value >= 10. {
        format!("{} {unit}", value.round())
    } else {
        format!("{value:.1} {unit}")
    }
}
/// Where desktops show mounted drives to people: their own folder under
/// /run/media, or /media.
fn user_visible(mount: &std::path::Path) -> bool {
    mount.starts_with("/run/media/") || mount.starts_with("/media/")
}
/// A path UDisks gives as NUL-terminated bytes.
fn bytes_path(value: Option<&OwnedValue>) -> Option<PathBuf> {
    let bytes = Vec::<u8>::try_from(value?.try_clone().ok()?).ok()?;
    let path = PathBuf::from(OsStr::from_bytes(
        bytes.strip_suffix(&[0]).unwrap_or(&bytes),
    ));
    path.is_absolute().then_some(path)
}
/// The loop device holding a disk image this user attached, for `id`: the
/// loop device itself or one of its partitions. With the image's path.
fn attached_image<'a>(
    objects: &'a ManagedObjects,
    id: &'a str,
    interfaces: &'a HashMap<zbus::names::OwnedInterfaceName, Props>,
) -> Option<(&'a str, PathBuf)> {
    let loop_id = if interfaces.contains_key(LOOP) {
        id
    } else {
        path(interfaces.get(PARTITION)?, "Table")?
    };
    let device = objects
        .iter()
        .find(|(o, _)| o.as_str() == loop_id)?
        .1
        .get(LOOP)?;
    let uid = device
        .get("SetupByUID")
        .and_then(|v| u32::try_from(v).ok())?;
    if uid != rustix::process::getuid().as_raw() {
        return None;
    }
    Some((loop_id, bytes_path(device.get("BackingFile"))?))
}
fn volumes(objects: &ManagedObjects) -> Vec<Volume> {
    let unlocked: HashSet<_> = objects
        .values()
        .filter_map(|i| path(i.get(BLOCK)?, "CryptoBackingDevice"))
        .filter(|p| *p != "/")
        .collect();
    let mut rows = Vec::new();
    for (id, interfaces) in objects {
        let Some(b) = interfaces.get(BLOCK) else {
            continue;
        };
        // A volume the system asks desktops to hide still shows once it is
        // mounted where people see their drives, as GNOME's Files does: a
        // drive unlocked and mounted by hand can carry the hint.
        let ignored = b.get("HintIgnore").and_then(|v| bool::try_from(v).ok()) == Some(true)
            && !mount_points(interfaces.get(FS).and_then(|f| f.get("MountPoints")))
                .is_some_and(|p| user_visible(&p));
        if ignored || unlocked.contains(id.as_str()) {
            continue;
        }
        // A disk image this user attached shows as a drive of its own,
        // named after its file; ejecting it detaches it.
        let image = attached_image(objects, id.as_str(), interfaces).or_else(|| {
            // Unlocked from an encrypted image, through its encrypted volume.
            let backing = path(b, "CryptoBackingDevice")?;
            let (id, interfaces) = objects.iter().find(|(id, _)| id.as_str() == backing)?;
            attached_image(objects, id.as_str(), interfaces)
        });
        let (drive_id, drive) = if let Some((loop_id, _)) = &image {
            (*loop_id, None)
        } else {
            let backing = path(b, "CryptoBackingDevice")
                .and_then(|p| objects.iter().find(|(id, _)| id.as_str() == p))
                .and_then(|(_, i)| i.get(BLOCK));
            let Some(drive_id) = path(b, "Drive")
                .filter(|p| *p != "/")
                .or_else(|| backing.and_then(|b| path(b, "Drive")))
            else {
                continue;
            };
            let Some(drive) = objects
                .iter()
                .find(|(id, _)| id.as_str() == drive_id)
                .and_then(|(_, i)| i.get(DRIVE))
            else {
                continue;
            };
            (drive_id, Some(drive))
        };
        // An internal disk's volumes show as GNOME's Files shows them: those
        // not in use by the system, such as another system's partition,
        // unmounted or mounted where people see their drives. The system's
        // own are mounted elsewhere; EFI, reserved and recovery partitions
        // UDisks already hides.
        let internal = drive.is_some_and(|d| !external(d));
        let locked = string(b, "IdUsage") == "crypto";
        let filesystem = interfaces.get(FS);
        if filesystem.is_none() && !locked {
            continue;
        }
        let mount = filesystem
            .and_then(|p| p.get("MountPoints"))
            .and_then(|v| Vec::<Vec<u8>>::try_from(v.try_clone().ok()?).ok())
            .into_iter()
            .flatten()
            .filter_map(|p| {
                let path = PathBuf::from(OsStr::from_bytes(p.strip_suffix(&[0]).unwrap_or(&p)));
                path.is_absolute().then_some(path)
            })
            .min();
        if internal && mount.as_deref().is_some_and(|p| !user_visible(p)) {
            continue;
        }
        if mount.as_deref().is_some_and(|p| {
            p == std::path::Path::new("/")
                || p.starts_with("/boot")
                || p.starts_with("/sysroot")
                || p == std::path::Path::new("/home")
                || p == std::path::Path::new("/usr")
                || p == std::path::Path::new("/var")
        }) {
            continue;
        }
        let device = id.as_str().rsplit('/').next().unwrap_or("volume");
        let name = [string(b, "HintName"), string(b, "IdLabel")]
            .into_iter()
            .find(|s| !s.is_empty())
            .map(|s| crate::names::label(s.as_ref()))
            .unwrap_or_else(|| {
                if let Some((_, file)) = &image {
                    return file
                        .file_name()
                        .map_or_else(|| device.to_owned(), crate::names::label);
                }
                // Unlabelled, it is named by the system on it, or else by
                // its size, as GNOME does.
                if let Some(system) =
                    installed_system(objects, id.as_str(), interfaces, mount.as_deref())
                {
                    return system.name();
                }
                match b.get("Size").and_then(|v| u64::try_from(v).ok()) {
                    Some(size) if size > 0 => format!("{} Volume", volume_size(size)),
                    _ => device.to_owned(),
                }
            });
        let state = if locked {
            "Locked"
        } else if mount.is_none() {
            "Unmounted"
        } else {
            ""
        };
        let system = installed_system(objects, id.as_str(), interfaces, mount.as_deref());
        let icon = if image.is_some() {
            "disk-image"
        } else if let Some(system) = &system {
            system.icon()
        } else {
            drive.map_or("hard-drive", drive_icon)
        };
        rows.push(Volume {
            id: id.to_string(),
            name,
            mount,
            state,
            drive: drive_id.to_owned(),
            locked,
            icon,
            internal,
            system,
        });
    }
    // A disk with no filesystem still belongs in Places (for example a blank USB stick).
    // Partition-table entries are represented by their volume rows above.
    for (id, i) in objects {
        if i.contains_key(FS)
            || i.contains_key("org.freedesktop.UDisks2.Partition")
            || i.contains_key("org.freedesktop.UDisks2.PartitionTable")
        {
            continue;
        }
        let Some(b) = i.get(BLOCK) else { continue };
        if !string(b, "IdUsage").is_empty()
            || b.get("HintIgnore").and_then(|v| bool::try_from(v).ok()) == Some(true)
        {
            continue;
        }
        let Some(drive_id) = path(b, "Drive") else {
            continue;
        };
        let Some(drive) = objects
            .iter()
            .find(|(p, _)| p.as_str() == drive_id)
            .and_then(|(_, i)| i.get(DRIVE))
            .filter(|p| external(p))
        else {
            continue;
        };
        if drive
            .get("MediaAvailable")
            .and_then(|v| bool::try_from(v).ok())
            == Some(false)
        {
            continue;
        }
        let model = string(drive, "Model").trim();
        let name = if model.is_empty() {
            id.as_str().rsplit('/').next().unwrap_or("Disk")
        } else {
            model
        };
        rows.push(Volume {
            id: id.to_string(),
            name: crate::names::label(name.as_ref()),
            mount: None,
            state: "No filesystem",
            drive: drive_id.to_owned(),
            locked: false,
            icon: drive_icon(drive),
            internal: false,
            system: None,
        });
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    for i in 0..rows.len() {
        let end = rows[i..]
            .iter()
            .take_while(|v| v.name == rows[i].name)
            .count();
        if end > 1 {
            for row in &mut rows[i..i + end] {
                row.name.push_str(&format!(
                    " ({})",
                    row.id.rsplit('/').next().unwrap_or("volume")
                ));
            }
        }
    }
    rows
}
type Options<'a> = HashMap<&'a str, zbus::zvariant::Value<'a>>;
fn mount_points(value: Option<&OwnedValue>) -> Option<PathBuf> {
    Vec::<Vec<u8>>::try_from(value?.try_clone().ok()?)
        .ok()?
        .into_iter()
        .map(|p| PathBuf::from(OsStr::from_bytes(p.strip_suffix(&[0]).unwrap_or(&p))))
        .filter(|p| p.is_absolute())
        .min()
}
async fn call(
    bus: &Connection,
    path: &str,
    interface: &str,
    method: &str,
    body: &(impl zbus::export::serde::Serialize + zbus::zvariant::DynamicType),
) -> zbus::Result<zbus::Message> {
    bus.call_method(Some(SERVICE), path, Some(interface), method, body)
        .await
}
/// Whether the kernel refused to mount a filesystem because its device is
/// read-only: one not closed cleanly has a journal to replay first.
fn read_only_refusal(e: &zbus::Error) -> bool {
    let text = match e {
        zbus::Error::MethodError(_, text, _) => text.clone().unwrap_or_default(),
        other => other.to_string(),
    }
    .to_lowercase();
    text.contains("cannot mount") && text.contains("read-only")
}
/// Mount options that open a filesystem of `kind` read-only without replaying
/// its journal: it shows as it was when last written cleanly.
fn recovery_options(kind: &str) -> Option<&'static str> {
    match kind {
        "ext3" | "ext4" => Some("ro,noload"),
        "btrfs" => Some("ro,rescue=nologreplay"),
        "xfs" => Some("ro,norecovery"),
        _ => None,
    }
}
/// Mounts the filesystem at `id` and returns where. A filesystem that is
/// already mounted (the desktop may have done it) returns its mount point.
/// One that wasn't closed cleanly, on a read-only device (a disk image on a
/// drive mounted read-only), is opened without replaying its journal.
async fn mount_on(bus: &Connection, id: &str) -> zbus::Result<PathBuf> {
    let mut mounted = call(bus, id, FS, "Mount", &(Options::new(),)).await;
    if let Err(e) = &mounted
        && read_only_refusal(e)
    {
        let kind = call(
            bus,
            id,
            "org.freedesktop.DBus.Properties",
            "Get",
            &(BLOCK, "IdType"),
        )
        .await
        .ok()
        .and_then(|r| r.body().deserialize::<OwnedValue>().ok())
        .and_then(|v| String::try_from(v).ok())
        .unwrap_or_default();
        if let Some(options) = recovery_options(&kind) {
            let mut retry = Options::new();
            retry.insert("options", options.into());
            if let Ok(reply) = call(bus, id, FS, "Mount", &(retry,)).await {
                mounted = Ok(reply);
            }
        }
    }
    match mounted {
        Ok(reply) => Ok(PathBuf::from(reply.body().deserialize::<String>()?)),
        Err(e) => {
            let reply = call(
                bus,
                id,
                "org.freedesktop.DBus.Properties",
                "Get",
                &(FS, "MountPoints"),
            )
            .await;
            let points = reply
                .ok()
                .and_then(|r| r.body().deserialize::<OwnedValue>().ok());
            mount_points(points.as_ref()).ok_or(e)
        }
    }
}
pub async fn mount(id: String) -> zbus::Result<PathBuf> {
    mount_on(&Connection::system().await?, &id).await
}
/// Unlocks an encrypted volume with `passphrase`, then mounts what it holds.
pub async fn unlock(id: String, passphrase: String) -> zbus::Result<PathBuf> {
    let bus = Connection::system().await?;
    let reply = call(
        &bus,
        &id,
        ENCRYPTED,
        "Unlock",
        &(passphrase.as_str(), Options::new()),
    )
    .await?;
    drop(passphrase);
    let clear: zbus::zvariant::OwnedObjectPath = reply.body().deserialize()?;
    // The unlocked device's filesystem interface can appear a moment later.
    let mut last = None;
    for _ in 0..20 {
        match mount_on(&bus, clear.as_str()).await {
            Ok(path) => return Ok(path),
            Err(e) => last = Some(e),
        }
        async_io::Timer::after(Duration::from_millis(100)).await;
    }
    Err(last.unwrap_or_else(|| zbus::Error::Failure("Unlocked, but nothing to mount".into())))
}
/// What opening a disk image came to.
#[derive(Debug, PartialEq, Eq)]
pub enum ImageOpened {
    /// Mounted here.
    Mounted(PathBuf),
    /// Encrypted: this volume is to be unlocked, which then mounts it.
    Locked(String),
}
/// Whether block `id` belongs to the attached image `device`: the image
/// itself, one of its partitions, or a volume unlocked from either.
fn on_image(objects: &ManagedObjects, id: &str, device: &str) -> bool {
    let Some((_, interfaces)) = objects.iter().find(|(o, _)| o.as_str() == id) else {
        return false;
    };
    let partition_of_image = |i: &HashMap<zbus::names::OwnedInterfaceName, Props>| {
        i.get(PARTITION).and_then(|p| path(p, "Table")) == Some(device)
    };
    if id == device || partition_of_image(interfaces) {
        return true;
    }
    interfaces
        .get(BLOCK)
        .and_then(|b| path(b, "CryptoBackingDevice"))
        .and_then(|backing| objects.iter().find(|(o, _)| o.as_str() == backing))
        .is_some_and(|(backing, i)| backing.as_str() == device || partition_of_image(i))
}
/// Attaches the disk image at `file` read-only, as GNOME's Disk Image
/// Mounter does, and mounts what it holds, returning where the first of it
/// is; an encrypted image is left attached for its passphrase. An image
/// already attached is opened from there rather than attached twice. One
/// with nothing to mount or unlock is detached again.
pub async fn mount_image(file: PathBuf) -> zbus::Result<ImageOpened> {
    let bus = Connection::system().await?;
    let proxy = ObjectManagerProxy::builder(&bus)
        .destination(SERVICE)?
        .path(ROOT)?
        .build()
        .await?;
    let objects = proxy.get_managed_objects().await?;
    let attached = objects.iter().find_map(|(id, i)| {
        attached_image(&objects, id.as_str(), i)
            .filter(|(loop_id, backing)| *loop_id == id.as_str() && *backing == file)
            .map(|(loop_id, _)| loop_id.to_owned())
    });
    let device = match attached {
        Some(device) => device,
        None => {
            let image =
                std::fs::File::open(&file).map_err(|e| zbus::Error::Failure(e.to_string()))?;
            let mut options = Options::new();
            options.insert("read-only", true.into());
            let reply = call(
                &bus,
                MANAGER,
                MANAGER_INTERFACE,
                "LoopSetup",
                &(
                    zbus::zvariant::Fd::from(std::os::fd::AsFd::as_fd(&image)),
                    options,
                ),
            )
            .await?;
            reply
                .body()
                .deserialize::<zbus::zvariant::OwnedObjectPath>()?
                .to_string()
        }
    };
    // Its partitions and filesystems appear a moment after it is attached.
    let mut last = None;
    for _ in 0..30 {
        let objects = proxy.get_managed_objects().await?;
        let ours: Vec<_> = objects
            .iter()
            .filter(|(id, _)| on_image(&objects, id.as_str(), &device))
            .collect();
        let mut filesystems: Vec<_> = ours
            .iter()
            .filter(|(_, i)| i.contains_key(FS))
            .map(|(id, _)| id.to_string())
            .collect();
        filesystems.sort();
        let mut first = None;
        for id in &filesystems {
            match mount_on(&bus, id).await {
                Ok(path) => {
                    first.get_or_insert(path);
                }
                Err(e) => last = Some(e),
            }
        }
        if let Some(path) = first {
            return Ok(ImageOpened::Mounted(path));
        }
        // Encrypted and still locked: its passphrase opens it.
        let mut locked: Vec<_> = ours
            .iter()
            .filter(|(id, i)| {
                i.contains_key(ENCRYPTED)
                    && !objects.values().any(|o| {
                        o.get(BLOCK).and_then(|b| path(b, "CryptoBackingDevice"))
                            == Some(id.as_str())
                    })
            })
            .map(|(id, _)| id.to_string())
            .collect();
        locked.sort();
        if let Some(id) = locked.into_iter().next() {
            return Ok(ImageOpened::Locked(id));
        }
        async_io::Timer::after(Duration::from_millis(100)).await;
    }
    let _ = call(&bus, &device, LOOP, "Delete", &(Options::new(),)).await;
    Err(last.unwrap_or_else(|| {
        zbus::Error::Failure("This image has nothing Jellyfiche can open.".into())
    }))
}
/// Unmounts the one volume `id`, as an internal disk's are, and locks the
/// encrypted volume it was unlocked from, if it was.
pub async fn unmount(id: String) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    call(&bus, &id, FS, "Unmount", &(Options::new(),)).await?;
    let backing = call(
        &bus,
        &id,
        "org.freedesktop.DBus.Properties",
        "Get",
        &(BLOCK, "CryptoBackingDevice"),
    )
    .await
    .ok()
    .and_then(|r| r.body().deserialize::<OwnedValue>().ok())
    .and_then(|v| zbus::zvariant::OwnedObjectPath::try_from(v).ok())
    .filter(|p| p.as_str() != "/");
    if let Some(backing) = backing {
        call(
            &bus,
            backing.as_str(),
            ENCRYPTED,
            "Lock",
            &(Options::new(),),
        )
        .await?;
    }
    Ok(())
}
/// Unmounts every filesystem on `drive` and locks its unlocked encrypted
/// volumes. The drive stays connected, so it can be mounted again, and once
/// unmounted it is safe to unplug.
pub async fn eject(drive: String) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let proxy = ObjectManagerProxy::builder(&bus)
        .destination(SERVICE)?
        .path(ROOT)?
        .build()
        .await?;
    let objects = proxy.get_managed_objects().await?;
    // A disk image: unmount what it holds, then detach it.
    if objects
        .iter()
        .any(|(id, i)| id.as_str() == drive && i.contains_key(LOOP))
    {
        let ours = objects.iter();
        let ours = ours.filter(|(id, _)| on_image(&objects, id.as_str(), &drive));
        empty(&bus, &objects, &ours.collect::<Vec<_>>()).await?;
        call(&bus, &drive, LOOP, "Delete", &(Options::new(),)).await?;
        return Ok(());
    }
    let on_drive = |b: &Props| {
        path(b, "Drive") == Some(drive.as_str())
            || path(b, "CryptoBackingDevice")
                .and_then(|p| objects.iter().find(|(id, _)| id.as_str() == p))
                .and_then(|(_, i)| i.get(BLOCK))
                .and_then(|b| path(b, "Drive"))
                == Some(drive.as_str())
    };
    let blocks: Vec<_> = objects
        .iter()
        .filter(|(_, i)| i.get(BLOCK).is_some_and(on_drive))
        .collect();
    empty(&bus, &objects, &blocks).await
}
/// Unmounts all that's mounted of `blocks`, and locks what was unlocked.
async fn empty(
    bus: &Connection,
    objects: &ManagedObjects,
    blocks: &[(
        &zbus::zvariant::OwnedObjectPath,
        &HashMap<zbus::names::OwnedInterfaceName, Props>,
    )],
) -> zbus::Result<()> {
    for (id, interfaces) in blocks {
        if mount_points(interfaces.get(FS).and_then(|f| f.get("MountPoints"))).is_some() {
            call(bus, id.as_str(), FS, "Unmount", &(Options::new(),)).await?;
        }
    }
    for (id, interfaces) in blocks {
        let unlocked = objects.values().any(|i| {
            i.get(BLOCK).and_then(|b| path(b, "CryptoBackingDevice")) == Some(id.as_str())
        });
        if interfaces.contains_key(ENCRYPTED) && unlocked {
            call(bus, id.as_str(), ENCRYPTED, "Lock", &(Options::new(),)).await?;
        }
    }
    Ok(())
}
/// A sentence for a failed drive action, without D-Bus error names.
pub fn describe(e: &zbus::Error) -> String {
    let (name, text) = match e {
        zbus::Error::MethodError(name, text, _) => {
            (name.as_str(), text.clone().unwrap_or_default())
        }
        other => ("", other.to_string()),
    };
    let lower = text.to_lowercase();
    if name.ends_with("NotAuthorized") || name.ends_with("NotAuthorizedDismissed") {
        "You aren't allowed to do that with this drive.".into()
    } else if lower.contains("cannot mount") && lower.contains("read-only") {
        "It can't be opened read-only: its filesystem wasn't closed cleanly, and the \
         changes it still has to write can't go to a read-only drive."
            .into()
    } else if name.ends_with("DeviceBusy") || lower.contains("target is busy") {
        "The drive is in use. Close any files or programs using it, then try again.".into()
    } else if lower.contains("passphrase")
        || lower.contains("no key available")
        || lower.contains("operation not permitted") && lower.contains("unlock")
    {
        "That passphrase isn't right.".into()
    } else if text.is_empty() {
        "The drive didn't respond.".into()
    } else {
        text
    }
}
pub async fn monitor(tx: async_channel::Sender<Vec<Volume>>) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let rule = MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .sender(SERVICE)?
        .path_namespace(ROOT)?
        .build();
    let mut events = MessageStream::for_match_rule(rule, &bus, Some(64)).await?;
    let proxy = ObjectManagerProxy::builder(&bus)
        .destination(SERVICE)?
        .path(ROOT)?
        .build()
        .await?;
    loop {
        let rows = volumes(&proxy.get_managed_objects().await?);
        if tx.send(rows).await.is_err() {
            return Ok(());
        }
        match events.next().await {
            Some(Ok(_)) => (),
            Some(Err(e)) => return Err(e),
            None => return Ok(()),
        }
        async_io::Timer::after(Duration::from_millis(100)).await;
        while matches!(
            futures_lite::future::poll_once(events.next()).await,
            Some(Some(Ok(_)))
        ) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::zvariant::{OwnedObjectPath, Value};
    fn value(v: Value<'_>) -> OwnedValue {
        OwnedValue::try_from(v).unwrap()
    }
    fn id(s: &str) -> OwnedObjectPath {
        OwnedObjectPath::try_from(format!("{ROOT}/{s}")).unwrap()
    }
    #[test]
    fn drive_errors_read_as_sentences() {
        let error = |name: &str, text: &str| {
            let message = zbus::Message::method_call("/", "Unlock")
                .unwrap()
                .build(&())
                .unwrap();
            let reply = zbus::Message::error(&message.header(), name)
                .unwrap()
                .build(&(text,))
                .unwrap();
            zbus::Error::from(reply)
        };
        assert_eq!(
            describe(&error(
                "org.freedesktop.UDisks2.Error.DeviceBusy",
                "target is busy"
            )),
            "The drive is in use. Close any files or programs using it, then try again."
        );
        assert_eq!(
            describe(&error(
                "org.freedesktop.UDisks2.Error.Failed",
                "Error unlocking /dev/sdb1: Failed to activate device: Incorrect passphrase."
            )),
            "That passphrase isn't right."
        );
        assert_eq!(
            describe(&error(
                "org.freedesktop.UDisks2.Error.NotAuthorizedDismissed",
                ""
            )),
            "You aren't allowed to do that with this drive."
        );
    }
    #[test]
    fn internal_disks_show_volumes_the_system_doesnt_use() {
        // A second internal disk with Windows on it, beside the system's own.
        let drive = id("drives/samsung");
        let mut objects = ManagedObjects::new();
        objects.entry(drive.clone()).or_default().insert(
            DRIVE.try_into().unwrap(),
            Props::from([
                ("ConnectionBus".into(), value(Value::from("nvme"))),
                ("Removable".into(), false.into()),
                ("RotationRate".into(), value(Value::from(0i32))),
            ]),
        );
        let mounts = |path: &[u8]| {
            Props::from([(
                "MountPoints".into(),
                value(Value::from(vec![[path, &[0]].concat()])),
            )])
        };
        for (device, label, mounted) in [
            ("block_devices/nvme1n1p2", "", None),
            ("block_devices/nvme0n1p3", "fedora", Some(&b"/sysroot"[..])),
            ("block_devices/nvme0n1p2", "boot", Some(&b"/boot"[..])),
            ("block_devices/blank", "-", None),
        ] {
            let entry = objects.entry(id(device)).or_default();
            entry.insert(
                BLOCK.try_into().unwrap(),
                Props::from([
                    ("Drive".into(), value(Value::from(drive.clone()))),
                    ("IdLabel".into(), value(Value::from(label))),
                    ("Size".into(), value(Value::from(511_150_000_000u64))),
                ]),
            );
            if label != "-" {
                entry.insert(
                    FS.try_into().unwrap(),
                    mounted.map_or_else(Props::new, mounts),
                );
            }
        }
        // Only the unused one shows, unlabelled so named by its size, as an
        // SSD; the system's own are mounted elsewhere, and a blank internal
        // disk isn't offered.
        let rows = volumes(&objects);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            (rows[0].name.as_str(), rows[0].state),
            ("511 GB Volume", "Unmounted")
        );
        assert_eq!(rows[0].icon, "ssd");
        assert!(rows[0].internal, "it unmounts alone rather than ejecting");
        // Mounted where people see their drives, it stays.
        objects
            .get_mut(&id("block_devices/nvme1n1p2"))
            .unwrap()
            .insert(FS.try_into().unwrap(), mounts(b"/run/media/me/Windows"));
        assert_eq!(
            (
                volumes(&objects)[0].name.as_str(),
                volumes(&objects)[0].state
            ),
            ("511 GB Volume", "")
        );
        assert_eq!(volume_size(2_500_000_000_000), "2.5 TB");
        assert_eq!(volume_size(16_000_000), "16 MB");
    }
    #[test]
    fn drive_lifecycle_preserves_native_mount_path() {
        let drive = id("drives/example");
        let partition = id("block_devices/sda1");
        let mut objects = ManagedObjects::new();
        objects.entry(drive.clone()).or_default().insert(
            DRIVE.try_into().unwrap(),
            Props::from([("Model".into(), value(Value::from("Portable SSD")))]),
        );
        let interfaces = objects.entry(partition.clone()).or_default();
        interfaces.insert(
            BLOCK.try_into().unwrap(),
            Props::from([
                ("Drive".into(), value(Value::from(drive.clone()))),
                ("IdLabel".into(), value(Value::from("Backup"))),
            ]),
        );
        interfaces.insert(FS.try_into().unwrap(), Props::new());
        objects
            .get_mut(&drive)
            .unwrap()
            .get_mut(DRIVE)
            .unwrap()
            .insert("ConnectionBus".into(), value(Value::from("usb")));
        assert_eq!(
            (
                volumes(&objects)[0].name.as_str(),
                volumes(&objects)[0].state
            ),
            ("Backup", "Unmounted")
        );
        let raw = b"/run/media/me/disk\xff";
        let mounts = Value::from(vec![[&raw[..], &[0]].concat()]);
        objects
            .get_mut(&partition)
            .unwrap()
            .get_mut(FS)
            .unwrap()
            .insert("MountPoints".into(), value(mounts));
        let rows = volumes(&objects);
        assert_eq!((rows[0].name.as_str(), rows[0].state), ("Backup", ""));
        assert_eq!(rows[0].mount.as_ref().unwrap().as_os_str().as_bytes(), raw);
        // Asked to be hidden, it still shows while mounted where people
        // see their drives, and goes once unmounted.
        objects
            .get_mut(&partition)
            .unwrap()
            .get_mut(BLOCK)
            .unwrap()
            .insert("HintIgnore".into(), true.into());
        assert_eq!(volumes(&objects).len(), 1);
        objects
            .get_mut(&partition)
            .unwrap()
            .get_mut(FS)
            .unwrap()
            .remove("MountPoints");
        assert!(volumes(&objects).is_empty());
        objects.remove(&partition);
        assert!(volumes(&objects).is_empty());
    }
    #[test]
    fn a_drive_unlocked_by_hand_shows_while_mounted() {
        // A USB drive whose encrypted partition was unlocked outside the
        // desktop: the unlocked volume carries the hint to hide it and has no
        // drive of its own, only its encrypted partition.
        let drive = id("drives/usb");
        let partition = id("block_devices/sdb1");
        let clear = id("block_devices/dm_2d1");
        let mut objects = ManagedObjects::new();
        objects.entry(drive.clone()).or_default().insert(
            DRIVE.try_into().unwrap(),
            Props::from([("ConnectionBus".into(), value(Value::from("usb")))]),
        );
        let encrypted = objects.entry(partition.clone()).or_default();
        encrypted.insert(
            BLOCK.try_into().unwrap(),
            Props::from([
                ("Drive".into(), value(Value::from(drive.clone()))),
                ("IdUsage".into(), value(Value::from("crypto"))),
            ]),
        );
        encrypted.insert(ENCRYPTED.try_into().unwrap(), Props::new());
        let mounts = Value::from(vec![b"/run/media/me/gallery\0".to_vec()]);
        let unlocked = objects.entry(clear.clone()).or_default();
        unlocked.insert(
            BLOCK.try_into().unwrap(),
            Props::from([
                (
                    "Drive".into(),
                    value(Value::from(OwnedObjectPath::try_from("/").unwrap())),
                ),
                (
                    "CryptoBackingDevice".into(),
                    value(Value::from(partition.clone())),
                ),
                ("IdLabel".into(), value(Value::from("gallery"))),
                ("HintIgnore".into(), true.into()),
            ]),
        );
        unlocked.insert(
            FS.try_into().unwrap(),
            Props::from([("MountPoints".into(), value(mounts))]),
        );
        let rows = volumes(&objects);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!((rows[0].name.as_str(), rows[0].state), ("gallery", ""));
        assert_eq!(
            rows[0].mount.as_deref(),
            Some(std::path::Path::new("/run/media/me/gallery"))
        );
        assert_eq!(
            rows[0].drive,
            drive.as_str(),
            "ejecting it acts on its drive"
        );
        // Mounted somewhere private instead, it stays hidden.
        let elsewhere = Value::from(vec![b"/srv/gallery\0".to_vec()]);
        objects
            .get_mut(&clear)
            .unwrap()
            .get_mut(FS)
            .unwrap()
            .insert("MountPoints".into(), value(elsewhere));
        assert!(volumes(&objects).is_empty());
    }
    #[test]
    fn attached_images_show_as_drives_named_after_their_file() {
        let me = rustix::process::getuid().as_raw();
        let image = id("block_devices/loop0");
        let part = id("block_devices/loop0p1");
        let no_drive = OwnedObjectPath::try_from("/").unwrap();
        let mut objects = ManagedObjects::new();
        let looped = objects.entry(image.clone()).or_default();
        looped.insert(
            BLOCK.try_into().unwrap(),
            Props::from([("Drive".into(), value(Value::from(no_drive.clone())))]),
        );
        looped.insert(
            LOOP.try_into().unwrap(),
            Props::from([
                (
                    "BackingFile".into(),
                    value(Value::from(b"/home/me/Fedora.img\0".to_vec())),
                ),
                ("SetupByUID".into(), value(Value::from(me))),
            ]),
        );
        let partition = objects.entry(part.clone()).or_default();
        partition.insert(
            BLOCK.try_into().unwrap(),
            Props::from([("Drive".into(), value(Value::from(no_drive.clone())))]),
        );
        partition.insert(
            PARTITION.try_into().unwrap(),
            Props::from([("Table".into(), value(Value::from(image.clone())))]),
        );
        partition.insert(
            FS.try_into().unwrap(),
            Props::from([(
                "MountPoints".into(),
                value(Value::from(vec![b"/run/media/me/Fedora\0".to_vec()])),
            )]),
        );
        let rows = volumes(&objects);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!((rows[0].name.as_str(), rows[0].state), ("Fedora.img", ""));
        assert_eq!(rows[0].icon, "disk-image");
        assert_eq!(
            rows[0].drive,
            image.as_str(),
            "ejecting it detaches the image"
        );
        assert_eq!(
            rows[0].mount.as_deref(),
            Some(std::path::Path::new("/run/media/me/Fedora"))
        );
        // Someone else's image is theirs to see.
        objects
            .get_mut(&image)
            .unwrap()
            .get_mut(LOOP)
            .unwrap()
            .insert("SetupByUID".into(), value(Value::from(me.wrapping_add(1))));
        assert!(volumes(&objects).is_empty());
    }
    #[test]
    fn an_encrypted_image_unlocks_like_a_drive() {
        // A LUKS container written straight to an image, no partitions.
        let me = rustix::process::getuid().as_raw();
        let image = id("block_devices/loop1");
        let clear = id("block_devices/dm_2d3");
        let no_drive = OwnedObjectPath::try_from("/").unwrap();
        let mut objects = ManagedObjects::new();
        let looped = objects.entry(image.clone()).or_default();
        looped.insert(
            BLOCK.try_into().unwrap(),
            Props::from([
                ("Drive".into(), value(Value::from(no_drive.clone()))),
                ("IdUsage".into(), value(Value::from("crypto"))),
            ]),
        );
        looped.insert(ENCRYPTED.try_into().unwrap(), Props::new());
        looped.insert(
            LOOP.try_into().unwrap(),
            Props::from([
                (
                    "BackingFile".into(),
                    value(Value::from(b"/run/media/me/gallery/media.img\0".to_vec())),
                ),
                ("SetupByUID".into(), value(Value::from(me))),
            ]),
        );
        let rows = volumes(&objects);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(
            (rows[0].name.as_str(), rows[0].state),
            ("media.img", "Locked")
        );
        assert!(rows[0].locked);
        assert_eq!(
            rows[0].id,
            image.as_str(),
            "its passphrase unlocks the image"
        );
        // Unlocked, the volume inside is the image's, and shows mounted.
        let unlocked = objects.entry(clear.clone()).or_default();
        unlocked.insert(
            BLOCK.try_into().unwrap(),
            Props::from([
                ("Drive".into(), value(Value::from(no_drive))),
                (
                    "CryptoBackingDevice".into(),
                    value(Value::from(image.clone())),
                ),
                ("IdLabel".into(), value(Value::from("media"))),
            ]),
        );
        unlocked.insert(
            FS.try_into().unwrap(),
            Props::from([(
                "MountPoints".into(),
                value(Value::from(vec![b"/run/media/me/media\0".to_vec()])),
            )]),
        );
        assert!(on_image(&objects, clear.as_str(), image.as_str()));
        assert!(!on_image(
            &objects,
            clear.as_str(),
            "/org/freedesktop/UDisks2/block_devices/loop9"
        ));
        let rows = volumes(&objects);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].name, "media");
        assert_eq!(
            rows[0].drive,
            image.as_str(),
            "ejecting it detaches the image"
        );
    }
    #[test]
    fn unclean_filesystems_on_read_only_devices_open_without_replay() {
        let refused = zbus::Error::MethodError(
            zbus::names::OwnedErrorName::try_from("org.freedesktop.UDisks2.Error.Failed").unwrap(),
            Some(
                "Error mounting /dev/dm-3 at /run/media/me/media: cannot mount \
                 /dev/mapper/luks-e6a63340-e109-43ab-8a32-353cca4aecc6 read-only"
                    .into(),
            ),
            zbus::message::Message::method_call("/", "Ping")
                .unwrap()
                .build(&())
                .unwrap(),
        );
        assert!(read_only_refusal(&refused));
        assert!(!read_only_refusal(&zbus::Error::Failure(
            "target is busy".into()
        )));
        assert_eq!(recovery_options("ext4"), Some("ro,noload"));
        assert_eq!(recovery_options("btrfs"), Some("ro,rescue=nologreplay"));
        assert_eq!(recovery_options("vfat"), None);
        assert!(describe(&refused).starts_with("It can't be opened read-only"));
    }
    #[test]
    fn drives_show_what_they_are() {
        let drive = |props: Vec<(&str, OwnedValue)>| -> Props {
            props.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
        };
        let usb = || value(Value::from("usb"));
        // UDisks calls every USB drive removable; a portable SSD, like your
        // Samsung T5 and T7, has fixed media that doesn't spin.
        let ssd = drive(vec![
            ("ConnectionBus", usb()),
            ("Removable", true.into()),
            ("RotationRate", value(Value::from(0i32))),
        ]);
        assert_eq!(drive_icon(&ssd), "ssd");
        // A spinning or unknown one is a hard drive.
        let spinning = drive(vec![
            ("ConnectionBus", usb()),
            ("Removable", true.into()),
            ("RotationRate", value(Value::from(5400i32))),
        ]);
        assert_eq!(drive_icon(&spinning), "hard-drive");
        assert_eq!(
            drive_icon(&drive(vec![("ConnectionBus", usb())])),
            "hard-drive"
        );
        // A thumb drive's media is removable.
        assert_eq!(
            drive_icon(&drive(vec![
                ("ConnectionBus", usb()),
                ("Removable", true.into()),
                ("MediaRemovable", true.into()),
            ])),
            "usb-stick"
        );
        assert_eq!(
            drive_icon(&drive(vec![
                ("ConnectionBus", usb()),
                ("Optical", true.into()),
                ("Removable", true.into()),
            ])),
            "disc"
        );
        assert_eq!(
            drive_icon(&drive(vec![(
                "MediaCompatibility",
                value(Value::from(vec!["flash_sd".to_string()]))
            )])),
            "sd-card"
        );
        assert_eq!(
            drive_icon(&drive(vec![("ConnectionBus", value(Value::from("sdio")))])),
            "sd-card"
        );
    }
    #[test]
    fn installed_systems_are_named_and_shown_as_such() {
        let drive = id("drives/second");
        let disk = id("block_devices/nvme1n1");
        let mut objects = ManagedObjects::new();
        objects.entry(drive.clone()).or_default().insert(
            DRIVE.try_into().unwrap(),
            Props::from([("ConnectionBus".into(), value(Value::from("nvme")))]),
        );
        let part = |kind: &str| {
            Props::from([
                ("Table".into(), value(Value::from(disk.clone()))),
                ("Type".into(), value(Value::from(kind))),
            ])
        };
        let block = |fs: &str| {
            Props::from([
                ("Drive".into(), value(Value::from(drive.clone()))),
                ("IdType".into(), value(Value::from(fs))),
                ("Size".into(), value(Value::from(511_150_000_000u64))),
            ])
        };
        // Windows: NTFS beside its reserved partition, as on your NVMe drive.
        let windows = objects.entry(id("block_devices/nvme1n1p2")).or_default();
        windows.insert(BLOCK.try_into().unwrap(), block("ntfs"));
        windows.insert(FS.try_into().unwrap(), Props::new());
        windows.insert(
            PARTITION.try_into().unwrap(),
            part("ebd0a0a2-b9e5-4433-87c0-68b6b72699c7"),
        );
        let reserved = objects.entry(id("block_devices/nvme1n1p1")).or_default();
        reserved.insert(
            BLOCK.try_into().unwrap(),
            Props::from([("HintIgnore".into(), true.into())]),
        );
        reserved.insert(
            PARTITION.try_into().unwrap(),
            part("E3C9E316-0B5C-4DB8-817D-F92DF00215AE"),
        );
        let rows = volumes(&objects);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].name, "Windows");
        assert_eq!(rows[0].icon, "windows");
        assert_eq!(rows[0].system, Some(System::Windows));
        // Without Windows' own partitions beside it, NTFS is just a volume.
        objects.remove(&id("block_devices/nvme1n1p1"));
        assert_eq!(volumes(&objects)[0].name, "511 GB Volume");
        // A partition marked as a Linux system's root.
        let linux = objects.entry(id("block_devices/nvme1n1p3")).or_default();
        linux.insert(BLOCK.try_into().unwrap(), block("ext4"));
        linux.insert(FS.try_into().unwrap(), Props::new());
        linux.insert(
            PARTITION.try_into().unwrap(),
            part("4f68bce3-e8cd-4db1-96e7-fbcaf984b709"),
        );
        let linux = volumes(&objects)
            .into_iter()
            .find(|v| v.id.ends_with("nvme1n1p3"))
            .unwrap();
        assert_eq!((linux.name.as_str(), linux.icon), ("Linux", "linux"));
        // Labelled with its distribution, a Linux filesystem takes its logo.
        for (label, icon) in [
            ("fedora_silverblue", "fedora"),
            ("Ubuntu 24.04", "ubuntu"),
            ("arch", "archlinux"),
            ("debian-root", "debian"),
            ("openSUSE-Tumbleweed", "opensuse"),
            ("rhel9", "redhat"),
            ("archive", "linux"),
        ] {
            let block = objects
                .get_mut(&id("block_devices/nvme1n1p3"))
                .unwrap()
                .get_mut(BLOCK)
                .unwrap();
            block.insert("IdLabel".into(), value(Value::from(label)));
            let row = volumes(&objects)
                .into_iter()
                .find(|v| v.id.ends_with("nvme1n1p3"))
                .unwrap();
            assert_eq!(row.icon, icon, "{label}");
        }
        objects
            .get_mut(&id("block_devices/nvme1n1p3"))
            .unwrap()
            .get_mut(BLOCK)
            .unwrap()
            .insert("IdLabel".into(), value(Value::from("")));
        // macOS and the BSDs, by their partition types.
        for (kind, name, icon) in [
            ("7c3457ef-0000-11aa-aa11-00306543ecac", "macOS", "apple"),
            ("516e7cba-6ecf-11d6-8ff8-00022d09712b", "FreeBSD", "freebsd"),
            ("824cc7a0-36a8-11e3-890a-952519ad3f61", "OpenBSD", "bsd"),
            ("49f48d5a-b10e-11dc-b99b-0019d1879648", "NetBSD", "bsd"),
        ] {
            objects
                .get_mut(&id("block_devices/nvme1n1p3"))
                .unwrap()
                .insert(PARTITION.try_into().unwrap(), part(kind));
            let row = volumes(&objects)
                .into_iter()
                .find(|v| v.id.ends_with("nvme1n1p3"))
                .unwrap();
            assert_eq!((row.name.as_str(), row.icon), (name, icon));
        }
        // Mounted, a Linux system is named after its distribution.
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("etc")).unwrap();
        std::fs::write(
            root.path().join("etc/os-release"),
            "NAME=\"Fedora Linux\"\nID=fedora\n",
        )
        .unwrap();
        let fedora = installed_system(&objects, "x", &HashMap::new(), Some(root.path()));
        assert_eq!(
            fedora,
            Some(System::Linux(Some("Fedora Linux".into()), Some("fedora")))
        );
        assert_eq!(fedora.unwrap().name(), "Fedora Linux");
        // A distribution without a logo here takes the penguin.
        std::fs::write(
            root.path().join("etc/os-release"),
            "NAME=\"Linux Mint\"\nID=linuxmint\n",
        )
        .unwrap();
        let mint = installed_system(&objects, "x", &HashMap::new(), Some(root.path())).unwrap();
        assert_eq!((mint.name().as_str(), mint.icon()), ("Linux Mint", "linux"));
    }
}
