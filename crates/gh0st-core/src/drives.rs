//! USB drives: what is plugged in, what is mounted, and how to mount it.
//!
//! The shell scans `/sys/block` when the kernel says something changed and
//! asks `gh0st-helper drive mount NAME` for each new part. The helper
//! checks the name again here, probes it with `blkid -p` and mounts it under
//! `/run/media/<user>/`. Files lists drives from mountinfo, so a drive
//! mounted by anything else under that folder shows and ejects too.
//!
//! Each reader takes text or a root path, so the tests run on any host.

use std::path::{Path, PathBuf};

/// Drives mount in a folder per user under this one. `/run` is tmpfs, so a
/// crash leaves no stale folders past a reboot.
pub const BASE: &str = "/run/media";
/// The longest mount folder name, in bytes.
const NAME_MAX: usize = 32;
const SECTOR: u64 = 512;
/// The EFI system partition, by GPT type and by MBR type.
const ESP_GPT: &str = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b";
const ESP_MBR: &str = "0xef";

/// The folder `user`'s drives mount in.
pub fn base(user: &str) -> PathBuf {
    Path::new(BASE).join(user)
}

/// A kernel block device name: `sda1`, `mmcblk1p1`. Nothing else reaches
/// a path.
pub fn is_name(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// One mountable piece of a USB disk: a partition, or the whole disk when
/// it has no partitions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub disk: String,
    pub dev: (u32, u32),
    pub bytes: u64,
    /// The disk's insertion number: the same name on a new plug is a new
    /// drive.
    pub seq: u64,
    pub model: String,
}

/// The USB disks under `sys` (`/sys`), and their parts. A disk that holds a
/// system mount in `mountinfo` (`/` or `/boot/firmware`) is skipped, as is
/// one with no medium.
pub fn scan(sys: &Path, mountinfo: &str) -> Vec<Part> {
    let system: Vec<(u32, u32)> = parse_mountinfo(mountinfo)
        .into_iter()
        .filter(|m| m.point == Path::new("/") || m.point == Path::new("/boot/firmware"))
        .map(|m| m.dev)
        .collect();
    let block = sys.join("block");
    let mut disks: Vec<String> = match std::fs::read_dir(&block) {
        Ok(d) => d
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| is_name(n))
            .collect(),
        Err(_) => return Vec::new(),
    };
    disks.sort();
    let mut out = Vec::new();
    for disk in disks {
        let dir = block.join(&disk);
        if !on_usb(&dir) {
            continue;
        }
        let parts = partitions(&dir);
        let mut devs: Vec<(u32, u32)> = parts.iter().filter_map(|p| dev_of(&dir.join(p))).collect();
        devs.extend(dev_of(&dir));
        if devs.iter().any(|d| system.contains(d)) {
            continue;
        }
        let seq = read_u64(&dir.join("diskseq")).unwrap_or(0);
        let model = model(&dir);
        let names = if parts.is_empty() {
            vec![String::new()]
        } else {
            parts
        };
        for p in names {
            let (name, pdir) = if p.is_empty() {
                (disk.clone(), dir.clone())
            } else {
                (p.clone(), dir.join(&p))
            };
            let bytes = read_u64(&pdir.join("size")).unwrap_or(0) * SECTOR;
            let Some(dev) = dev_of(&pdir) else { continue };
            if bytes == 0 {
                continue;
            }
            out.push(Part {
                name,
                disk: disk.clone(),
                dev,
                bytes,
                seq,
                model: model.clone(),
            });
        }
    }
    out
}

/// The disk a part belongs to, `sda` for `sda1`, if it is on USB.
pub fn disk_of(sys: &Path, mountinfo: &str, name: &str) -> Option<String> {
    scan(sys, mountinfo)
        .into_iter()
        .find(|p| p.name == name)
        .map(|p| p.disk)
}

/// Whether the device's sysfs path runs through a USB bus (`.../usb1/...`).
fn on_usb(dir: &Path) -> bool {
    let Ok(target) = std::fs::read_link(dir) else {
        return false;
    };
    target.components().any(|c| {
        let s = c.as_os_str().to_string_lossy();
        s.strip_prefix("usb")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

fn partitions(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|d| {
            d.flatten()
                .filter(|e| e.path().join("partition").exists())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| is_name(n))
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

fn dev_of(dir: &Path) -> Option<(u32, u32)> {
    let s = std::fs::read_to_string(dir.join("dev")).ok()?;
    let (a, b) = s.trim().split_once(':')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn read_u64(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn model(dir: &Path) -> String {
    let read = |f: &str| {
        std::fs::read_to_string(dir.join("device").join(f))
            .map(|s| s.trim().to_string())
            .unwrap_or_default()
    };
    let (vendor, model) = (read("vendor"), read("model"));
    let s = format!("{vendor} {model}");
    clean(s.trim())
}

/// One line of mountinfo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    pub dev: (u32, u32),
    pub point: PathBuf,
    pub fs: String,
    pub source: String,
    pub read_only: bool,
}

/// Parses `/proc/self/mountinfo`. Lines it can't read are skipped.
pub fn parse_mountinfo(text: &str) -> Vec<Mount> {
    text.lines().filter_map(mount_line).collect()
}

fn mount_line(line: &str) -> Option<Mount> {
    let (head, tail) = line.split_once(" - ")?;
    let h: Vec<&str> = head.split(' ').collect();
    let t: Vec<&str> = tail.split(' ').collect();
    let (a, b) = h.get(2)?.split_once(':')?;
    let opts = h.get(5)?;
    Some(Mount {
        dev: (a.parse().ok()?, b.parse().ok()?),
        point: PathBuf::from(unescape(h.get(4)?)),
        fs: t.first()?.to_string(),
        source: unescape(t.get(1)?),
        read_only: opts.split(',').any(|o| o == "ro"),
    })
}

/// mountinfo writes space, tab, newline and backslash as `\ooo`.
fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\'
            && i + 3 < b.len()
            && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c))
        {
            out.push((b[i + 1] - b'0') * 64 + (b[i + 2] - b'0') * 8 + (b[i + 3] - b'0'));
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A mounted drive: a mount right under `base`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    pub name: String,
    pub point: PathBuf,
    pub source: String,
    pub fs: String,
    pub read_only: bool,
}

impl Drive {
    /// The kernel name of the device, `sda1` for `/dev/sda1`.
    pub fn device(&self) -> Option<&str> {
        self.source.strip_prefix("/dev/").filter(|n| is_name(n))
    }
}

/// The drives mounted right under `base`, in mount order.
pub fn mounts(mountinfo: &str, base: &Path) -> Vec<Drive> {
    let mut out: Vec<Drive> = Vec::new();
    for m in parse_mountinfo(mountinfo) {
        if m.point.parent() != Some(base) {
            continue;
        }
        let Some(name) = m.point.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let d = Drive {
            name: name.to_string(),
            point: m.point.clone(),
            source: m.source,
            fs: m.fs,
            read_only: m.read_only,
        };
        // A later mount on the same folder hides the earlier one.
        out.retain(|o| o.point != d.point);
        out.push(d);
    }
    out
}

/// The filesystems a drive may hold. Never `auto`: the kernel's guess runs
/// every parser it has on what a stranger's stick holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fs {
    Vfat,
    Exfat,
    Ntfs,
    Iso9660,
    Udf,
    Ext4,
}

impl Fs {
    /// From blkid's `TYPE`.
    pub fn from_blkid(t: &str) -> Option<Fs> {
        Some(match t {
            "vfat" => Fs::Vfat,
            "exfat" => Fs::Exfat,
            "ntfs" => Fs::Ntfs,
            "iso9660" => Fs::Iso9660,
            "udf" => Fs::Udf,
            "ext2" | "ext3" | "ext4" => Fs::Ext4,
            _ => return None,
        })
    }

    /// The kernel's name for it.
    pub fn kernel(self) -> &'static str {
        match self {
            Fs::Vfat => "vfat",
            Fs::Exfat => "exfat",
            Fs::Ntfs => "ntfs3",
            Fs::Iso9660 => "iso9660",
            Fs::Udf => "udf",
            Fs::Ext4 => "ext4",
        }
    }

    /// Discs mount read-only.
    pub fn read_only(self) -> bool {
        matches!(self, Fs::Iso9660 | Fs::Udf)
    }

    /// The mount data. Every mount is also nosuid and nodev. The user owns
    /// what a filesystem without owners holds; ext4 keeps its own.
    pub fn data(self, uid: u32, gid: u32) -> String {
        let own = format!("uid={uid},gid={gid}");
        match self {
            Fs::Vfat => format!("{own},dmask=0077,fmask=0177,shortname=mixed,utf8=1,flush"),
            Fs::Exfat | Fs::Ntfs => format!("{own},dmask=0077,fmask=0177,iocharset=utf8"),
            Fs::Iso9660 => format!("{own},iocharset=utf8,mode=0400,dmode=0500"),
            Fs::Udf => format!("{own},iocharset=utf8"),
            Fs::Ext4 => String::new(),
        }
    }
}

/// What `blkid -p -o export` says of a device.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Probe {
    pub usage: String,
    pub fs: String,
    pub label: String,
    pub part_type: String,
}

pub fn parse_blkid(text: &str) -> Probe {
    let mut p = Probe::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        // export mode escapes shell characters with a backslash.
        let v: String = {
            let mut s = String::new();
            let mut esc = false;
            for c in v.chars() {
                if c == '\\' && !esc {
                    esc = true;
                    continue;
                }
                esc = false;
                s.push(c);
            }
            s
        };
        match k {
            "USAGE" => p.usage = v,
            "TYPE" => p.fs = v,
            "LABEL" => p.label = v,
            "PART_ENTRY_TYPE" => p.part_type = v.to_ascii_lowercase(),
            _ => {}
        }
    }
    p
}

/// What to do with a probed part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Mount(Fs),
    /// Nothing to show: a partition table, swap, a blank or EFI partition.
    Skip,
    /// A filesystem we don't mount, by blkid's name.
    Unsupported(String),
}

pub fn verdict(p: &Probe) -> Verdict {
    if p.part_type == ESP_GPT || p.part_type == ESP_MBR || p.usage != "filesystem" {
        return Verdict::Skip;
    }
    match Fs::from_blkid(&p.fs) {
        Some(fs) => Verdict::Mount(fs),
        None if p.fs.is_empty() => Verdict::Skip,
        None => Verdict::Unsupported(p.fs.clone()),
    }
}

/// The mount folder's name for a drive labelled `label`: no slashes,
/// control characters or leading dots, at most 32 bytes, "USB drive" when
/// nothing is left, and " 2", " 3" past a name in `taken`.
pub fn mount_name(label: &str, taken: &[String]) -> String {
    let mut s = clean(label);
    s = s.trim_start_matches('.').trim().to_string();
    if s.is_empty() {
        s = "USB drive".to_string();
    }
    let mut n = 1;
    loop {
        let suffix = if n == 1 {
            String::new()
        } else {
            format!(" {n}")
        };
        let mut name = s.clone();
        while name.len() + suffix.len() > NAME_MAX {
            name.pop();
        }
        let name = format!("{}{suffix}", name.trim_end());
        if !taken.contains(&name) {
            return name;
        }
        n += 1;
    }
}

fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && *c != '/')
        .collect::<String>()
        .trim()
        .to_string()
}

/// The names of processes under `proc` with a file, folder or program
/// under `point`: who holds a busy drive.
pub fn holders(proc: &Path, point: &Path) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let Ok(dir) = std::fs::read_dir(proc) else {
        return names;
    };
    for e in dir.flatten() {
        let Some(pid) = e
            .file_name()
            .to_str()
            .filter(|n| n.bytes().all(|b| b.is_ascii_digit()))
            .map(String::from)
        else {
            continue;
        };
        let p = proc.join(&pid);
        let under = |l: &Path| std::fs::read_link(l).is_ok_and(|t| t.starts_with(point));
        let holds = under(&p.join("cwd"))
            || under(&p.join("exe"))
            || under(&p.join("root"))
            || std::fs::read_dir(p.join("fd"))
                .is_ok_and(|mut fds| fds.any(|f| f.is_ok_and(|f| under(&f.path()))));
        if !holds {
            continue;
        }
        let c = std::fs::read_to_string(p.join("comm")).unwrap_or_default();
        let c = c.trim().to_string();
        if !c.is_empty() && !names.contains(&c) {
            names.push(c);
        }
    }
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn tree(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("gh0st-drives-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("block")).unwrap();
        root
    }

    fn write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A disk at `devices/<bus path>/<name>`, linked from `block/<name>`.
    fn disk(
        root: &Path,
        name: &str,
        bus: &str,
        dev: &str,
        sectors: u64,
        parts: &[(&str, &str, u64)],
    ) {
        let real = root.join("devices").join(bus).join(name);
        write(&real.join("dev"), dev);
        write(&real.join("size"), &format!("{sectors}\n"));
        write(&real.join("diskseq"), "7\n");
        write(&real.join("device/vendor"), "Kingston");
        write(&real.join("device/model"), "DataTraveler 3.0 ");
        for (p, d, s) in parts {
            write(&real.join(p).join("partition"), "1");
            write(&real.join(p).join("dev"), d);
            write(&real.join(p).join("size"), &s.to_string());
        }
        symlink(
            Path::new("..").join("devices").join(bus).join(name),
            root.join("block").join(name),
        )
        .unwrap();
    }

    const USB: &str =
        "platform/soc/3f980000.usb/usb1/1-1/1-1.2/1-1.2:1.0/host0/target0:0:0/0:0:0:0/block";
    const MMC: &str = "platform/soc/3f202000.mmc/mmc_host/mmc0/mmc0:aaaa/block";
    const INFO: &str = "\
22 1 179:2 / / rw,noatime shared:1 - ext4 /dev/mmcblk0p2 rw
25 22 179:1 / /boot/firmware rw,relatime shared:7 - vfat /dev/mmcblk0p1 rw
40 22 8:1 / /run/media/lol/KINGSTON rw,nosuid,nodev shared:9 - vfat /dev/sda1 rw,uid=1000
41 22 8:17 / /run/media/lol/My\\040Disc ro,nosuid,nodev shared:9 - iso9660 /dev/sdb1 ro
42 40 0:50 / /run/media/lol/KINGSTON/deeper rw shared:10 - tmpfs tmpfs rw
";

    #[test]
    fn names_are_kernel_names_only() {
        assert!(is_name("sda1"));
        assert!(is_name("mmcblk1p1"));
        for bad in [
            "",
            "../sda",
            "sda 1",
            "Sda",
            "1sda",
            "sda/1",
            &"a".repeat(33),
        ] {
            assert!(!is_name(bad), "{bad}");
        }
    }

    #[test]
    fn scan_finds_usb_parts_and_skips_the_card() {
        let root = tree("scan");
        disk(
            &root,
            "mmcblk0",
            MMC,
            "179:0",
            1000,
            &[("mmcblk0p1", "179:1", 10), ("mmcblk0p2", "179:2", 900)],
        );
        disk(
            &root,
            "sda",
            USB,
            "8:0",
            2000,
            &[("sda1", "8:1", 1000), ("sda2", "8:2", 900)],
        );
        disk(&root, "sdb", USB, "8:16", 3000, &[]);
        disk(&root, "sdc", USB, "8:32", 0, &[]);
        let parts = scan(&root, INFO);
        let names: Vec<&str> = parts.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["sda1", "sda2", "sdb"]);
        assert_eq!(parts[0].disk, "sda");
        assert_eq!(parts[0].dev, (8, 1));
        assert_eq!(parts[0].bytes, 512_000);
        assert_eq!(parts[0].seq, 7);
        assert_eq!(parts[0].model, "Kingston DataTraveler 3.0");
        assert_eq!(parts[2].disk, "sdb");
        assert_eq!(disk_of(&root, INFO, "sda2").as_deref(), Some("sda"));
        assert_eq!(disk_of(&root, INFO, "mmcblk0p2"), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_usb_disk_holding_the_system_is_skipped() {
        let root = tree("system");
        disk(
            &root,
            "sda",
            USB,
            "8:0",
            2000,
            &[("sda1", "8:1", 100), ("sda2", "8:2", 1900)],
        );
        let info = "22 1 8:2 / / rw - ext4 /dev/sda2 rw\n";
        assert!(scan(&root, info).is_empty());
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn mounts_lists_drives_right_under_the_base() {
        let d = mounts(INFO, &base("lol"));
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].name, "KINGSTON");
        assert_eq!(d[0].device(), Some("sda1"));
        assert!(!d[0].read_only);
        assert_eq!(d[1].name, "My Disc");
        assert_eq!(d[1].fs, "iso9660");
        assert!(d[1].read_only);
        assert!(mounts(INFO, &base("other")).is_empty());
    }

    #[test]
    fn only_listed_filesystems_mount() {
        let probe = |t: &str| Probe {
            usage: "filesystem".into(),
            fs: t.into(),
            ..Probe::default()
        };
        assert_eq!(verdict(&probe("vfat")), Verdict::Mount(Fs::Vfat));
        assert_eq!(verdict(&probe("ntfs")), Verdict::Mount(Fs::Ntfs));
        assert_eq!(verdict(&probe("ext3")), Verdict::Mount(Fs::Ext4));
        assert_eq!(
            verdict(&probe("btrfs")),
            Verdict::Unsupported("btrfs".into())
        );
        assert_eq!(verdict(&probe("")), Verdict::Skip);
        let swap = Probe {
            usage: "other".into(),
            fs: "swap".into(),
            ..Probe::default()
        };
        assert_eq!(verdict(&swap), Verdict::Skip);
        assert_eq!(verdict(&Probe::default()), Verdict::Skip);
        let esp = Probe {
            part_type: ESP_GPT.into(),
            ..probe("vfat")
        };
        assert_eq!(verdict(&esp), Verdict::Skip);
        let esp_mbr = Probe {
            part_type: "0xef".into(),
            ..probe("vfat")
        };
        assert_eq!(verdict(&esp_mbr), Verdict::Skip);
    }

    #[test]
    fn blkid_export_parses() {
        let text = "DEVNAME=/dev/sda1\nLABEL=My\\ Stick\nUUID=1234-ABCD\nVERSION=FAT32\n\
                    TYPE=vfat\nUSAGE=filesystem\nPART_ENTRY_TYPE=C12A7328-F81F-11D2-BA4B-00A0C93EC93B\n";
        let p = parse_blkid(text);
        assert_eq!(p.label, "My Stick");
        assert_eq!(p.fs, "vfat");
        assert_eq!(p.usage, "filesystem");
        assert_eq!(verdict(&p), Verdict::Skip);
        let table = parse_blkid("DEVNAME=/dev/sda\nPTUUID=x\nPTTYPE=gpt\n");
        assert_eq!(verdict(&table), Verdict::Skip);
    }

    #[test]
    fn mount_names_are_safe_and_unique() {
        assert_eq!(mount_name("KINGSTON", &[]), "KINGSTON");
        assert_eq!(mount_name("../etc", &[]), "etc");
        assert_eq!(mount_name("a/b\nc", &[]), "abc");
        assert_eq!(mount_name("  ", &[]), "USB drive");
        assert_eq!(mount_name("...", &[]), "USB drive");
        let taken = vec!["USB drive".to_string(), "USB drive 2".to_string()];
        assert_eq!(mount_name("", &taken), "USB drive 3");
        let long = "x".repeat(40);
        assert_eq!(mount_name(&long, &[]).len(), 32);
        let t = vec!["x".repeat(32)];
        assert_eq!(mount_name(&long, &t), format!("{} 2", "x".repeat(30)));
        // Cut on a character boundary.
        assert_eq!(mount_name(&"é".repeat(20), &[]), "é".repeat(16));
    }

    #[test]
    fn data_owns_files_where_the_filesystem_has_no_owners() {
        assert!(Fs::Vfat.data(1000, 1000).starts_with("uid=1000,gid=1000,"));
        assert!(Fs::Exfat.data(1000, 1000).contains("fmask=0177"));
        assert_eq!(Fs::Ext4.data(1000, 1000), "");
        assert!(Fs::Iso9660.read_only() && Fs::Udf.read_only() && !Fs::Ntfs.read_only());
        assert_eq!(Fs::Ntfs.kernel(), "ntfs3");
    }

    #[test]
    fn holders_names_processes_under_the_mount() {
        let root = tree("proc");
        let point = root.join("media/KINGSTON");
        std::fs::create_dir_all(&point).unwrap();
        let p = root.join("proc/41");
        write(&p.join("comm"), "gh0st-media\n");
        std::fs::create_dir_all(p.join("fd")).unwrap();
        symlink(point.join("song.mp3"), p.join("fd/5")).unwrap();
        let q = root.join("proc/42");
        write(&q.join("comm"), "sh\n");
        symlink(&point, q.join("cwd")).unwrap();
        let r = root.join("proc/43");
        write(&r.join("comm"), "idle\n");
        symlink("/tmp", r.join("cwd")).unwrap();
        write(&root.join("proc/self"), "");
        assert_eq!(holders(&root.join("proc"), &point), ["gh0st-media", "sh"]);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
