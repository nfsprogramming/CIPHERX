//! Safe archive extraction (Phase 5 §24, §59, §60).
//!
//! Extracts tar / tar.gz archives with every entry validated before anything
//! is written:
//!
//! - absolute paths are rejected
//! - any path containing a `..` component is rejected (no normalization-and-
//!   accept, §59)
//! - symlink and hardlink entries are rejected outright (§60)
//! - only regular files and directories are extracted
//! - a resolved-path containment check guards against platform quirks
//! - entry-count and total-size caps protect against extraction bombs
//!
//! No registry entry currently ships archives; the extractor is tested with
//! real malicious archives built in tests (§57).

use cipherx_core::error::CipherxError;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// Extraction limits (extraction-bomb protection).
#[derive(Debug, Clone)]
pub struct ExtractionLimits {
    pub max_entries: usize,
    pub max_total_bytes: u64,
    pub max_file_bytes: u64,
}

impl Default for ExtractionLimits {
    fn default() -> Self {
        Self {
            max_entries: 10_000,
            max_total_bytes: 2 * 1024 * 1024 * 1024,
            max_file_bytes: 512 * 1024 * 1024,
        }
    }
}

/// Validates an archive entry path (§59): rejects absolute paths, `..`
/// components, empty names, and Windows-style drive prefixes.
pub fn validate_entry_path(raw: &str) -> Result<PathBuf, CipherxError> {
    let reject = |reason: &str| {
        CipherxError::installation(format!(
            "archive rejected: unsafe entry path '{raw}': {reason}"
        ))
    };
    if raw.is_empty() {
        return Err(reject("empty path"));
    }
    let path = Path::new(raw);
    if path.is_absolute() || raw.starts_with('/') || raw.starts_with('\\') {
        return Err(reject("absolute paths are not allowed"));
    }
    if raw.contains(':') && raw.len() >= 2 && raw.as_bytes()[1] == b':' {
        return Err(reject("drive-prefixed paths are not allowed"));
    }
    let mut safe = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => {
                if part.is_empty() || part == ".." || part.to_string_lossy().contains('\\') {
                    return Err(reject("unsafe path component"));
                }
                safe.push(part);
            }
            Component::CurDir => { /* tolerate redundant `./` */ }
            _ => return Err(reject("parent or root component")),
        }
    }
    if safe.as_os_str().is_empty() {
        return Err(reject("path resolves to nothing"));
    }
    Ok(safe)
}

/// Ensures `candidate` (already relative to `dest`) stays inside `dest` after
/// resolution (§59: validate the final resolved path, do not normalize-and-
/// blindly-accept).
fn ensure_containment(dest: &Path, relative: &Path) -> Result<PathBuf, CipherxError> {
    std::fs::create_dir_all(dest).map_err(|e| {
        CipherxError::storage_with_source("Failed to create extraction directory", e)
    })?;
    let dest_canonical = dest.canonicalize().map_err(|e| {
        CipherxError::storage_with_source("Failed to resolve extraction directory", e)
    })?;

    let target = dest.join(relative);
    let mut current = target.clone();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut resolved = dest_canonical.clone();
    while !current.exists() {
        match (current.file_name(), current.parent()) {
            (Some(name), Some(parent)) => {
                tail.push(name.to_os_string());
                current = parent.to_path_buf();
            }
            _ => break,
        }
    }
    if current.exists() {
        resolved = current.canonicalize().map_err(|e| {
            CipherxError::storage_with_source("Failed to resolve extraction path", e)
        })?;
    }
    tail.reverse();
    for part in &tail {
        resolved.push(part);
    }

    if !resolved.starts_with(&dest_canonical) {
        return Err(CipherxError::installation(format!(
            "archive rejected: entry escapes the extraction directory ({})",
            relative.display()
        )));
    }
    Ok(resolved)
}

/// Extracts a tar (optionally gzip-compressed) archive into `dest_dir` with
/// full entry validation. Returns the number of extracted entries.
pub fn extract_archive(
    archive_path: &Path,
    dest_dir: &Path,
    gzip: bool,
    limits: &ExtractionLimits,
) -> Result<usize, CipherxError> {
    let file = std::fs::File::open(archive_path).map_err(|e| {
        CipherxError::installation(format!(
            "cannot open archive {}: {e}",
            archive_path.display()
        ))
    })?;
    let reader: Box<dyn Read> = if gzip {
        Box::new(flate2::read::GzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let mut archive = tar::Archive::new(reader);
    archive.set_preserve_permissions(false);

    let mut extracted = 0usize;
    let mut total_bytes: u64 = 0;

    for entry in archive
        .entries()
        .map_err(|e| CipherxError::installation(format!("corrupt archive: {e}")))?
    {
        let mut entry =
            entry.map_err(|e| CipherxError::installation(format!("corrupt archive entry: {e}")))?;
        if extracted >= limits.max_entries {
            return Err(CipherxError::installation(
                "archive rejected: too many entries",
            ));
        }
        let header_path = entry
            .path()
            .map_err(|e| CipherxError::installation(format!("corrupt archive entry path: {e}")))?
            .to_string_lossy()
            .to_string();
        let relative = validate_entry_path(&header_path)?;

        match entry.header().entry_type() {
            tar::EntryType::Regular => {
                let size = entry.size();
                if size > limits.max_file_bytes || total_bytes + size > limits.max_total_bytes {
                    return Err(CipherxError::installation(
                        "archive rejected: size limits exceeded",
                    ));
                }
                let target = ensure_containment(dest_dir, &relative)?;
                if let Some(parent) = target.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| {
                        CipherxError::storage_with_source(
                            "Failed to create extraction subdirectory",
                            e,
                        )
                    })?;
                }
                let mut out = std::fs::File::create(&target).map_err(|e| {
                    CipherxError::storage_with_source("Failed to create extracted file", e)
                })?;
                std::io::copy(&mut entry, &mut out)
                    .map_err(|e| CipherxError::installation(format!("extraction failed: {e}")))?;
                total_bytes += size;
                extracted += 1;
            }
            tar::EntryType::Directory => {
                ensure_containment(dest_dir, &relative)?;
                let target = dest_dir.join(&relative);
                std::fs::create_dir_all(&target).map_err(|e| {
                    CipherxError::storage_with_source("Failed to create extracted directory", e)
                })?;
                extracted += 1;
            }
            tar::EntryType::Symlink | tar::EntryType::Link => {
                // §60: never follow or recreate links during installation.
                return Err(CipherxError::installation(format!(
                    "archive rejected: symlink/hardlink entry '{header_path}' is not allowed"
                )));
            }
            other => {
                return Err(CipherxError::installation(format!(
                    "archive rejected: unexpected entry type '{other:?}' for '{header_path}'"
                )));
            }
        }
    }
    Ok(extracted)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use std::io::Write;

    fn build_tar(entries: &[(&str, Option<&[u8]>)], links: &[(&str, &str)]) -> Vec<u8> {
        let mut builder = tar::Builder::new(Vec::new());
        for (name, contents) in entries {
            match contents {
                Some(data) => {
                    let mut header = tar::Header::new_gnu();
                    header.set_size(data.len() as u64);
                    header.set_mode(0o644);
                    header.set_cksum();
                    builder.append_data(&mut header, name, *data).unwrap();
                }
                None => {
                    let mut header = tar::Header::new_gnu();
                    header.set_entry_type(tar::EntryType::Directory);
                    header.set_size(0);
                    header.set_cksum();
                    builder
                        .append_data(&mut header, name, std::io::empty())
                        .unwrap();
                }
            }
        }
        for (name, target) in links {
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            builder.append_link(&mut header, name, target).unwrap();
        }
        builder.into_inner().unwrap()
    }

    /// Crafts a raw tar entry with an arbitrary name — the safe `tar::Builder`
    /// refuses malicious names, so security tests must build them by hand.
    fn raw_tar_entry(name: &str, typeflag: u8, data: &[u8]) -> Vec<u8> {
        let mut header = [0u8; 512];
        let name_bytes = name.as_bytes();
        let copy_len = name_bytes.len().min(100);
        header[..copy_len].copy_from_slice(&name_bytes[..copy_len]);
        header[100..108].copy_from_slice(b"0000644\0");
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        let size_field = format!("{:011o}\0", data.len());
        header[124..136].copy_from_slice(size_field.as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[156] = typeflag;
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        // Checksum: sum of header bytes with the checksum field as spaces.
        let mut sum: u64 = 0;
        for (index, byte) in header.iter().enumerate() {
            sum += if (148..156).contains(&index) {
                32
            } else {
                *byte as u64
            };
        }
        let chksum = format!("{:06o}\0 ", sum);
        header[148..156].copy_from_slice(chksum.as_bytes());

        let mut out = header.to_vec();
        out.extend_from_slice(data);
        let padding = (512 - data.len() % 512) % 512;
        out.extend(std::iter::repeat_n(0u8, padding));
        out
    }

    fn raw_tar(entries: Vec<Vec<u8>>) -> Vec<u8> {
        let mut out = Vec::new();
        for entry in entries {
            out.extend(entry);
        }
        out.extend(std::iter::repeat_n(0u8, 1024));
        out
    }

    #[test]
    fn safe_archive_extracts() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("tool.tar");
        std::fs::write(
            &archive,
            build_tar(
                &[
                    ("tool/README", Some(b"hello".as_slice())),
                    ("tool/bin/tool", Some(b"#!/bin/sh".as_slice())),
                ],
                &[],
            ),
        )
        .unwrap();

        let dest = tempfile::tempdir().unwrap();
        let extracted =
            extract_archive(&archive, dest.path(), false, &ExtractionLimits::default()).unwrap();
        assert_eq!(extracted, 2);
        assert!(dest.path().join("tool/bin/tool").is_file());
        assert_eq!(
            std::fs::read(dest.path().join("tool/README")).unwrap(),
            b"hello".to_vec()
        );
    }

    #[test]
    fn gzipped_archive_extracts() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("tool.tar.gz");
        let plain = build_tar(&[("tool/data", Some(b"payload".as_slice()))], &[]);
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&plain).unwrap();
        std::fs::write(&archive, encoder.finish().unwrap()).unwrap();

        let dest = tempfile::tempdir().unwrap();
        extract_archive(&archive, dest.path(), true, &ExtractionLimits::default()).unwrap();
        assert_eq!(
            std::fs::read(dest.path().join("tool/data")).unwrap(),
            b"payload".to_vec()
        );
    }

    #[test]
    fn path_traversal_entries_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("evil.tar");
        std::fs::write(
            &archive,
            raw_tar(vec![raw_tar_entry("../../escaped", b'0', b"x")]),
        )
        .unwrap();
        let dest = tempfile::tempdir().unwrap();
        let error = extract_archive(&archive, dest.path(), false, &ExtractionLimits::default())
            .unwrap_err();
        assert!(error.to_string().contains("unsafe entry path"), "{error}");
        // Nothing escaped.
        assert!(!dest.path().join("escaped").exists());
    }

    #[test]
    fn intermediate_parent_traversal_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("evil.tar");
        std::fs::write(
            &archive,
            raw_tar(vec![raw_tar_entry("tool/../../outside", b'0', b"x")]),
        )
        .unwrap();
        let dest = tempfile::tempdir().unwrap();
        let error = extract_archive(&archive, dest.path(), false, &ExtractionLimits::default())
            .unwrap_err();
        assert!(error.to_string().contains("unsafe entry path"), "{error}");
    }

    #[test]
    fn absolute_path_entries_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("evil.tar");
        std::fs::write(
            &archive,
            raw_tar(vec![raw_tar_entry("/etc/escaped", b'0', b"x")]),
        )
        .unwrap();
        let dest = tempfile::tempdir().unwrap();
        let error = extract_archive(&archive, dest.path(), false, &ExtractionLimits::default())
            .unwrap_err();
        assert!(error.to_string().contains("absolute paths"));
    }

    #[test]
    fn symlink_entries_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("evil.tar");
        std::fs::write(&archive, build_tar(&[], &[("tool/link", "/etc/passwd")])).unwrap();
        let dest = tempfile::tempdir().unwrap();
        let error = extract_archive(&archive, dest.path(), false, &ExtractionLimits::default())
            .unwrap_err();
        assert!(error.to_string().contains("symlink"), "{error}");
    }

    #[test]
    fn entry_path_validator_is_strict() {
        assert!(validate_entry_path("tool/bin/x").is_ok());
        assert!(validate_entry_path("./tool/x").is_ok());
        assert!(validate_entry_path("../x").is_err());
        assert!(validate_entry_path("a/../../x").is_err());
        assert!(validate_entry_path("/abs").is_err());
        assert!(validate_entry_path("C:\\x").is_err());
        assert!(validate_entry_path("").is_err());
    }
}
