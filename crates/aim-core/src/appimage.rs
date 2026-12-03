//! What AIM learns from an AppImage file: its type, the `.upd_info` ELF section,
//! whether its runtime needs libfuse2, and (by running it with `--appimage-extract`)
//! its `.desktop` file and icon.

use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::error::{Error, Result};

const ELF_MAGIC: &[u8; 4] = b"\x7fELF";
/// The AppImage spec puts `AI` plus the type byte at offset 8, in the ELF padding.
const APPIMAGE_MAGIC_OFFSET: usize = 8;
const UPDATE_INFO_SECTION: &str = ".upd_info";
/// Old runtimes load libfuse2 at run time, so its file name is in the runtime;
/// the static runtimes since 2022 link FUSE in and never mention it.
const LIBFUSE2_NAME: &[u8] = b"libfuse.so.2";
/// Real runtimes have a few dozen sections; anything far above is a corrupt header.
const MAX_SECTIONS: usize = 4096;
const MAX_RUNTIME_SIZE: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inspection {
    pub update_info: Option<String>,
    pub needs_libfuse2: bool,
}

/// Checks that `path` is a type-2 AppImage and reads its ELF runtime.
pub fn inspect(path: &Path) -> Result<Inspection> {
    let mut file = File::open(path).map_err(Error::io(format!("opening {}", path.display())))?;
    let mut header = [0u8; 64];
    let read = read_up_to(&mut file, &mut header, path)?;
    check_magic(&header[..read], path)?;
    let elf = ElfLayout::parse(&mut file, &header, path)?;
    let update_info = elf
        .section(UPDATE_INFO_SECTION)
        .map(|(offset, size)| read_at(&mut file, offset, size, path))
        .transpose()?
        .map(|bytes| {
            let text = String::from_utf8_lossy(&bytes);
            text.trim_end_matches('\0').trim().to_owned()
        })
        .filter(|text| !text.is_empty());
    let runtime_size = elf.runtime_size.min(MAX_RUNTIME_SIZE);
    let runtime = read_at(&mut file, 0, runtime_size, path)?;
    let needs_libfuse2 = runtime
        .windows(LIBFUSE2_NAME.len())
        .any(|window| window == LIBFUSE2_NAME);
    Ok(Inspection {
        update_info,
        needs_libfuse2,
    })
}

/// Cheaper than [`inspect`]: only the magic bytes, for files AIM just downloaded.
pub fn check_type(path: &Path) -> Result<()> {
    let mut file = File::open(path).map_err(Error::io(format!("opening {}", path.display())))?;
    let mut header = [0u8; 16];
    let read = read_up_to(&mut file, &mut header, path)?;
    check_magic(&header[..read], path)
}

fn check_magic(header: &[u8], path: &Path) -> Result<()> {
    if header.len() < 11
        || &header[..4] != ELF_MAGIC
        || &header[APPIMAGE_MAGIC_OFFSET..APPIMAGE_MAGIC_OFFSET + 2] != b"AI"
    {
        return Err(Error::NotAnAppImage(path.to_path_buf()));
    }
    match header[APPIMAGE_MAGIC_OFFSET + 2] {
        2 => Ok(()),
        1 => Err(Error::UnsupportedAppImageType(path.to_path_buf())),
        _ => Err(Error::NotAnAppImage(path.to_path_buf())),
    }
}

/// The section table of the runtime. The squashfs image starts right after it,
/// which is how the runtime itself finds the image.
struct ElfLayout {
    /// (name, file offset, size)
    sections: Vec<(String, u64, u64)>,
    runtime_size: u64,
}

impl ElfLayout {
    fn parse(file: &mut File, header: &[u8; 64], path: &Path) -> Result<ElfLayout> {
        let invalid = |reason| Error::InvalidElf(path.to_path_buf(), reason);
        let is_64_bit = match header[4] {
            1 => false,
            2 => true,
            _ => return Err(invalid("unknown ELF class")),
        };
        if header[5] != 1 {
            return Err(invalid("only little-endian runtimes are supported"));
        }
        let (section_table_offset, entry_size, count, names_index) = if is_64_bit {
            (
                u64_at(header, 0x28),
                u16_at(header, 0x3a),
                u16_at(header, 0x3c),
                u16_at(header, 0x3e),
            )
        } else {
            let offset = u32_at(header, 0x20) as u64;
            (
                offset,
                u16_at(header, 0x2e),
                u16_at(header, 0x30),
                u16_at(header, 0x32),
            )
        };
        let (entry_size, count, names_index) =
            (entry_size as usize, count as usize, names_index as usize);
        let minimum_entry_size = if is_64_bit { 64 } else { 40 };
        if count > MAX_SECTIONS || (count > 0 && entry_size < minimum_entry_size) {
            return Err(invalid("implausible section header table"));
        }
        let table_size = (entry_size * count) as u64;
        let runtime_size = section_table_offset + table_size;
        let table = read_at(file, section_table_offset, table_size, path)?;
        let entries: Vec<(u32, u64, u64)> = table
            .chunks_exact(entry_size)
            .map(|entry| {
                if is_64_bit {
                    (u32_at(entry, 0), u64_at(entry, 24), u64_at(entry, 32))
                } else {
                    (
                        u32_at(entry, 0),
                        u32_at(entry, 16) as u64,
                        u32_at(entry, 20) as u64,
                    )
                }
            })
            .collect();
        let Some(&(_, names_offset, names_size)) = entries.get(names_index) else {
            return Ok(ElfLayout {
                sections: Vec::new(),
                runtime_size,
            });
        };
        let names = read_at(file, names_offset, names_size, path)?;
        let sections = entries
            .iter()
            .map(|&(name_offset, offset, size)| {
                let name = names
                    .get(name_offset as usize..)
                    .and_then(|rest| rest.split(|&byte| byte == 0).next())
                    .map(|name| String::from_utf8_lossy(name).into_owned())
                    .unwrap_or_default();
                (name, offset, size)
            })
            .collect();
        Ok(ElfLayout {
            sections,
            runtime_size,
        })
    }

    fn section(&self, name: &str) -> Option<(u64, u64)> {
        self.sections
            .iter()
            .find(|(section_name, _, _)| section_name == name)
            .map(|&(_, offset, size)| (offset, size))
    }
}

fn u16_at(bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([bytes[offset], bytes[offset + 1]])
}

fn u32_at(bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(bytes[offset..offset + 4].try_into().expect("slice of 4"))
}

fn u64_at(bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(bytes[offset..offset + 8].try_into().expect("slice of 8"))
}

fn read_up_to(file: &mut File, buffer: &mut [u8], path: &Path) -> Result<usize> {
    let mut filled = 0;
    while filled < buffer.len() {
        let read = file
            .read(&mut buffer[filled..])
            .map_err(Error::io(format!("reading {}", path.display())))?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    Ok(filled)
}

fn read_at(file: &mut File, offset: u64, size: u64, path: &Path) -> Result<Vec<u8>> {
    let length = file
        .metadata()
        .map_err(Error::io(format!("reading {}", path.display())))?
        .len();
    if offset.checked_add(size).is_none_or(|end| end > length) {
        return Err(Error::InvalidElf(
            path.to_path_buf(),
            "a section lies beyond the end of the file",
        ));
    }
    let mut bytes = vec![0; size as usize];
    file.seek(SeekFrom::Start(offset))
        .and_then(|_| file.read_exact(&mut bytes))
        .map_err(Error::io(format!("reading {}", path.display())))?;
    Ok(bytes)
}

/// The `.desktop` file and icon from the root of the AppImage.
#[derive(Debug, Clone)]
pub struct Extracted {
    /// The file name without `.desktop`, such as `obsidian`.
    pub desktop_stem: String,
    pub desktop_text: String,
    pub icon: Option<Icon>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub format: IconFormat,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconFormat {
    Png,
    Svg,
}

impl Icon {
    pub fn extension(&self) -> &'static str {
        match self.format {
            IconFormat::Png => "png",
            IconFormat::Svg => "svg",
        }
    }

    /// The hicolor size folder, such as `256x256` or `scalable`.
    pub fn size_folder(&self) -> String {
        match self.format {
            IconFormat::Svg => "scalable".to_owned(),
            // IHDR: width and height are the big-endian words at 16 and 20.
            IconFormat::Png if self.bytes.len() >= 24 => {
                let width = u32::from_be_bytes(self.bytes[16..20].try_into().expect("slice of 4"));
                let height = u32::from_be_bytes(self.bytes[20..24].try_into().expect("slice of 4"));
                format!("{width}x{height}")
            }
            IconFormat::Png => "256x256".to_owned(),
        }
    }

    fn detect(bytes: Vec<u8>) -> Option<Icon> {
        let format = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            IconFormat::Png
        } else if String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).contains("<svg") {
            IconFormat::Svg
        } else {
            return None;
        };
        Some(Icon { format, bytes })
    }
}

/// Runs `appimage --appimage-extract` for the root `.desktop` file and its icon.
/// This executes the AppImage's runtime (not the app). `appimage` must be executable.
pub fn extract(appimage: &Path) -> Result<Extracted> {
    let work_dir = TemporaryDir::create()?;
    let root = work_dir.path.join("squashfs-root");
    run_extract(appimage, &work_dir.path, "*.desktop")?;
    let missing_desktop_file = || Error::Extraction {
        path: appimage.to_path_buf(),
        message: "the AppImage has no .desktop file at its root".to_owned(),
    };
    let root_entry = root_desktop_file(&root).ok_or_else(missing_desktop_file)?;
    let desktop_file = materialize(appimage, &work_dir.path, &root, &root_entry)?
        .ok_or_else(missing_desktop_file)?;
    let desktop_text = fs::read_to_string(&desktop_file)
        .map_err(Error::io(format!("reading {}", desktop_file.display())))?;
    let desktop_stem = root_entry
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let icon_name = crate::desktop::DesktopEntry::parse(&desktop_text)?.icon;
    let icon = extract_icon(appimage, &work_dir.path, &root, icon_name.as_deref())?;
    Ok(Extracted {
        desktop_stem,
        desktop_text,
        icon,
    })
}

/// The icon named in the `.desktop` file (SVG preferred), else `.DirIcon`.
fn extract_icon(
    appimage: &Path,
    work_dir: &Path,
    root: &Path,
    name: Option<&str>,
) -> Result<Option<Icon>> {
    // An absolute or nested Icon= value cannot be matched at the root; .DirIcon still can.
    if let Some(name) = name.filter(|name| !name.contains('/')) {
        run_extract(appimage, work_dir, &format!("{name}.*"))?;
        for extension in ["svg", "png"] {
            let file = root.join(format!("{name}.{extension}"));
            if let Some(icon) = read_icon(appimage, work_dir, root, &file)? {
                return Ok(Some(icon));
            }
        }
    }
    run_extract(appimage, work_dir, ".DirIcon")?;
    read_icon(appimage, work_dir, root, &root.join(".DirIcon"))
}

fn read_icon(appimage: &Path, work_dir: &Path, root: &Path, file: &Path) -> Result<Option<Icon>> {
    let Some(file) = materialize(appimage, work_dir, root, file)? else {
        return Ok(None);
    };
    Ok(fs::read(file).ok().and_then(Icon::detect))
}

/// Root entries are often symlinks into `usr/share`, which an extraction by pattern
/// leaves dangling. Extracts each link target in turn and returns the real file, or
/// `None` if the file is missing or a link leads outside the image.
fn materialize(
    appimage: &Path,
    work_dir: &Path,
    root: &Path,
    file: &Path,
) -> Result<Option<PathBuf>> {
    const MAX_LINK_HOPS: usize = 8;
    let Ok(mut relative) = file.strip_prefix(root).map(Path::to_path_buf) else {
        return Ok(None);
    };
    for _ in 0..MAX_LINK_HOPS {
        let current = root.join(&relative);
        let Ok(metadata) = fs::symlink_metadata(&current) else {
            return Ok(None);
        };
        if !metadata.file_type().is_symlink() {
            return Ok(metadata.is_file().then_some(current));
        }
        let target =
            fs::read_link(&current).map_err(Error::io(format!("reading {}", current.display())))?;
        let Some(next) = relative
            .parent()
            .and_then(|parent| inside_image(&parent.join(target)))
        else {
            return Ok(None);
        };
        run_extract(appimage, work_dir, &next.to_string_lossy())?;
        relative = next;
    }
    Ok(None)
}

/// Resolves `.` and `..` in a path relative to the image root; `None` if it leaves the root.
fn inside_image(path: &Path) -> Option<PathBuf> {
    let mut parts: Vec<&std::ffi::OsStr> = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.iter().collect())
}

fn root_desktop_file(root: &Path) -> Option<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "desktop")
        })
        .collect();
    files.sort();
    files.into_iter().next()
}

fn run_extract(appimage: &Path, work_dir: &Path, pattern: &str) -> Result<()> {
    let output = Command::new(appimage)
        .arg("--appimage-extract")
        .arg(pattern)
        .current_dir(work_dir)
        .output()
        .map_err(Error::io(format!("running {}", appimage.display())))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(Error::Extraction {
        path: appimage.to_path_buf(),
        message: format!("{} {}", output.status, stderr.trim()),
    })
}

/// A folder under the system temp folder, deleted when dropped.
pub(crate) struct TemporaryDir {
    pub path: PathBuf,
}

impl TemporaryDir {
    pub fn create() -> Result<TemporaryDir> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "aim-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).map_err(Error::io(format!("creating {}", path.display())))?;
        Ok(TemporaryDir { path })
    }
}

impl Drop for TemporaryDir {
    fn drop(&mut self) {
        // Leftovers in the temp folder are harmless; there is nobody to report this to.
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 64-bit ELF header, a `.upd_info` section, a names section, and the section table.
    fn fake_appimage(update_info: &[u8], runtime_extra: &[u8]) -> Vec<u8> {
        let names = b"\0.upd_info\0.shstrtab\0";
        let update_info_offset = 64u64;
        let names_offset = update_info_offset + update_info.len() as u64;
        let extra_offset = names_offset + names.len() as u64;
        let table_offset = extra_offset + runtime_extra.len() as u64;

        let mut file = vec![0u8; 64];
        file[..4].copy_from_slice(ELF_MAGIC);
        file[4] = 2;
        file[5] = 1;
        file[8..11].copy_from_slice(b"AI\x02");
        file[0x28..0x30].copy_from_slice(&table_offset.to_le_bytes());
        file[0x3a..0x3c].copy_from_slice(&64u16.to_le_bytes());
        file[0x3c..0x3e].copy_from_slice(&3u16.to_le_bytes());
        file[0x3e..0x40].copy_from_slice(&2u16.to_le_bytes());
        file.extend_from_slice(update_info);
        file.extend_from_slice(names);
        file.extend_from_slice(runtime_extra);
        let section = |name: u32, offset: u64, size: u64| {
            let mut entry = vec![0u8; 64];
            entry[..4].copy_from_slice(&name.to_le_bytes());
            entry[24..32].copy_from_slice(&offset.to_le_bytes());
            entry[32..40].copy_from_slice(&size.to_le_bytes());
            entry
        };
        file.extend(section(0, 0, 0));
        file.extend(section(1, update_info_offset, update_info.len() as u64));
        file.extend(section(11, names_offset, names.len() as u64));
        file.extend_from_slice(b"hsqs squashfs would follow");
        file
    }

    fn write_temporary(name: &str, bytes: &[u8]) -> (TemporaryDir, PathBuf) {
        let dir = TemporaryDir::create().unwrap();
        let file = dir.path.join(name);
        fs::write(&file, bytes).unwrap();
        (dir, file)
    }

    #[test]
    fn reads_update_info_and_detects_libfuse2() {
        let info = b"gh-releases-zsync|owner|repo|latest|App-*.AppImage.zsync\0\0\0";
        let (_dir, file) =
            write_temporary("a.AppImage", &fake_appimage(info, b"dlopen libfuse.so.2"));
        let inspection = inspect(&file).unwrap();
        assert_eq!(
            inspection.update_info.as_deref(),
            Some("gh-releases-zsync|owner|repo|latest|App-*.AppImage.zsync")
        );
        assert!(inspection.needs_libfuse2);
    }

    #[test]
    fn empty_update_info_is_none() {
        let (_dir, file) = write_temporary("a.AppImage", &fake_appimage(&[0; 32], b""));
        let inspection = inspect(&file).unwrap();
        assert_eq!(inspection.update_info, None);
        assert!(!inspection.needs_libfuse2);
    }

    #[test]
    fn rejects_other_files() {
        let mut type_one = fake_appimage(b"", b"");
        type_one[10] = 1;
        let (_dir, file) = write_temporary("one.AppImage", &type_one);
        assert!(matches!(
            check_type(&file),
            Err(Error::UnsupportedAppImageType(_))
        ));
        let (_dir, file) = write_temporary("text", b"#!/bin/sh\necho hi\n");
        assert!(matches!(check_type(&file), Err(Error::NotAnAppImage(_))));
    }

    #[test]
    fn link_targets_must_stay_inside_the_image() {
        assert_eq!(
            inside_image(Path::new("./usr/share/../share/app.desktop")),
            Some(PathBuf::from("usr/share/app.desktop"))
        );
        assert_eq!(inside_image(Path::new("../etc/passwd")), None);
        assert_eq!(inside_image(Path::new("/etc/passwd")), None);
    }

    #[test]
    fn png_size_comes_from_the_header() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&128u32.to_be_bytes());
        png.extend_from_slice(&128u32.to_be_bytes());
        let icon = Icon::detect(png).unwrap();
        assert_eq!(icon.size_folder(), "128x128");
        assert_eq!(
            Icon::detect(b"<?xml?><svg/>".to_vec())
                .unwrap()
                .size_folder(),
            "scalable"
        );
        assert_eq!(Icon::detect(b"GIF89a".to_vec()), None);
    }
}
