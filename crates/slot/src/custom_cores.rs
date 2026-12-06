//! Generic external libretro core discovery, ELF64/aarch64 + libretro export validation,
//! archive extraction (.so / .zip / .tar.gz), and installation from GitHub releases or
//! uploaded files — with zero hardcoded repository specifics.

use std::io::Read;
use std::path::Path;
use std::process::Command;

use sha2::{Digest, Sha256};
use slot_store::{upsert_custom_core, Core, CustomCore, Platform, CORES_DIR};

const MAX_ARCHIVE_BYTES: usize = 64 * 1024 * 1024;
const MAX_SO_BYTES: usize = 48 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct GitHubSpec {
    pub owner: String,
    pub repo: String,
    pub tag: Option<String>,
}

impl GitHubSpec {
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }
}

#[derive(Clone, Debug)]
pub struct InfoMeta {
    pub corename: Option<String>,
    pub display_name: Option<String>,
    pub display_version: Option<String>,
    pub extensions: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ExtractedCore {
    pub id: String,
    pub name: String,
    pub file_name: String,
    pub so_bytes: Vec<u8>,
    pub sha256: String,
    pub version: Option<String>,
    pub inferred_platforms: Vec<Platform>,
}

#[derive(Clone, Debug)]
pub struct GitHubInspection {
    pub repo: String,
    pub tag: String,
    pub asset_name: String,
    pub core: ExtractedCore,
}

/// Parses a GitHub URL or `owner/repo` handle (optionally with `/releases/tag/<tag>` or `@<tag>`).
pub fn parse_github_spec(raw: &str) -> Result<GitHubSpec, String> {
    let mut s = raw.trim();
    if s.is_empty() {
        return Err("Enter a GitHub URL or owner/repo".into());
    }
    for prefix in [
        "https://github.com/",
        "http://github.com/",
        "https://www.github.com/",
        "http://www.github.com/",
        "github.com/",
        "www.github.com/",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest;
            break;
        }
    }
    s = s.trim_matches('/');
    let mut tag = None;
    if let Some((before, after)) = s.split_once('@') {
        if !after.trim().is_empty() {
            tag = Some(after.trim().to_string());
        }
        s = before;
    }
    let parts: Vec<&str> = s.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() < 2 {
        return Err("Use owner/repo or a https://github.com/owner/repo URL".into());
    }
    let owner = parts[0].trim();
    let repo = parts[1].trim().trim_end_matches(".git");
    let valid_seg = |seg: &str| {
        !seg.is_empty()
            && seg.len() <= 100
            && seg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    };
    if !valid_seg(owner) || !valid_seg(repo) {
        return Err("Invalid GitHub repository name".into());
    }
    if tag.is_none() && parts.len() >= 5 && parts[2] == "releases" && parts[3] == "tag" {
        let t = parts[4].trim();
        if !t.is_empty() {
            tag = Some(t.to_string());
        }
    }
    Ok(GitHubSpec {
        owner: owner.to_string(),
        repo: repo.to_string(),
        tag,
    })
}

/// Pure-Rust ELF64 validator: confirms `bytes` is a 64-bit little-endian ARM64 (`EM_AARCH64`)
/// Linux shared library (`ET_DYN`) exporting `retro_api_version` and `retro_get_system_info`,
/// and rejects Android Bionic libraries.
pub fn validate_libretro_elf(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 64 || &bytes[0..4] != b"\x7fELF" {
        return Err("Not an ELF shared library".into());
    }
    if bytes[4] != 2 {
        return Err("Core is 32-bit; unslot requires a 64-bit (aarch64) core".into());
    }
    if bytes[5] != 1 {
        return Err("Unsupported big-endian ELF binary".into());
    }
    let u16_le = |off: usize| -> Result<u16, String> {
        let slice: [u8; 2] = bytes
            .get(off..off + 2)
            .ok_or("Truncated ELF header")?
            .try_into()
            .map_err(|_| "Truncated ELF header")?;
        Ok(u16::from_le_bytes(slice))
    };
    let u32_le = |off: usize| -> Result<u32, String> {
        let slice: [u8; 4] = bytes
            .get(off..off + 4)
            .ok_or("Truncated ELF header")?
            .try_into()
            .map_err(|_| "Truncated ELF header")?;
        Ok(u32::from_le_bytes(slice))
    };
    let u64_le = |off: usize| -> Result<u64, String> {
        let slice: [u8; 8] = bytes
            .get(off..off + 8)
            .ok_or("Truncated ELF header")?
            .try_into()
            .map_err(|_| "Truncated ELF header")?;
        Ok(u64::from_le_bytes(slice))
    };

    let e_type = u16_le(16)?;
    let e_machine = u16_le(18)?;
    if e_type != 3 {
        return Err("ELF binary is not a shared library (.so)".into());
    }
    if e_machine != 183 {
        return Err(format!(
            "Wrong CPU architecture (ELF machine {e_machine}); expected ARM64 (aarch64)"
        ));
    }

    let e_shoff = u64_le(40)? as usize;
    let e_shentsize = u16_le(58)? as usize;
    let e_shnum = u16_le(60)? as usize;
    if e_shoff == 0 || e_shentsize < 64 || e_shnum == 0 {
        return Err("ELF is missing section headers to verify libretro exports".into());
    }

    struct Shdr {
        sh_type: u32,
        sh_offset: usize,
        sh_size: usize,
        sh_link: usize,
        sh_entsize: usize,
    }

    let mut sections = Vec::with_capacity(e_shnum.min(4096));
    for i in 0..e_shnum.min(4096) {
        let off = e_shoff
            .checked_add(i * e_shentsize)
            .ok_or("Bad ELF section table")?;
        if off + 64 > bytes.len() {
            return Err("Truncated ELF section table".into());
        }
        sections.push(Shdr {
            sh_type: u32_le(off + 4)?,
            sh_offset: u64_le(off + 24)? as usize,
            sh_size: u64_le(off + 32)? as usize,
            sh_link: u32_le(off + 40)? as usize,
            sh_entsize: u64_le(off + 56)? as usize,
        });
    }

    fn cstr(tab: &[u8], idx: usize) -> Option<&str> {
        let tail = tab.get(idx..)?;
        let end = tail.iter().position(|&b| b == 0)?;
        std::str::from_utf8(&tail[..end]).ok()
    }

    // Check SHT_DYNAMIC (6) DT_NEEDED entries to catch Android Bionic builds (`libc.so` vs `libc.so.6`).
    let mut needs_bionic = false;
    let mut needs_glibc = false;
    for sec in &sections {
        if sec.sh_type != 6 {
            continue;
        }
        let Some(strtab_sec) = sections.get(sec.sh_link) else {
            continue;
        };
        let Some(strtab) = bytes
            .get(strtab_sec.sh_offset..strtab_sec.sh_offset.saturating_add(strtab_sec.sh_size))
        else {
            continue;
        };
        let step = sec.sh_entsize.max(16);
        let mut pos = sec.sh_offset;
        let end = sec.sh_offset.saturating_add(sec.sh_size).min(bytes.len());
        while pos + 16 <= end {
            let tag = u64_le(pos)?;
            let val = u64_le(pos + 8)?;
            if tag == 0 {
                break;
            }
            if tag == 1 {
                if let Some(name) = cstr(strtab, val as usize) {
                    if name == "libc.so" || name == "libandroid.so" || name == "liblog.so" {
                        needs_bionic = true;
                    } else if name == "libc.so.6" {
                        needs_glibc = true;
                    }
                }
            }
            pos += step;
        }
    }
    if needs_bionic && !needs_glibc {
        return Err("This core was built for Android (Bionic), not Linux glibc".into());
    }

    // Check SHT_DYNSYM (11) exported symbols for `retro_api_version` & `retro_get_system_info`.
    let mut has_api = false;
    let mut has_info = false;
    for sec in &sections {
        if sec.sh_type != 11 {
            continue;
        }
        let Some(strtab_sec) = sections.get(sec.sh_link) else {
            continue;
        };
        let Some(strtab) = bytes
            .get(strtab_sec.sh_offset..strtab_sec.sh_offset.saturating_add(strtab_sec.sh_size))
        else {
            continue;
        };
        let step = sec.sh_entsize.max(24);
        let mut pos = sec.sh_offset;
        let end = sec.sh_offset.saturating_add(sec.sh_size).min(bytes.len());
        while pos + 24 <= end {
            let st_name = u32_le(pos)? as usize;
            let st_shndx = u16_le(pos + 6)?;
            if st_shndx != 0 && st_name != 0 {
                if let Some(name) = cstr(strtab, st_name) {
                    if name == "retro_api_version" {
                        has_api = true;
                    } else if name == "retro_get_system_info" {
                        has_info = true;
                    }
                }
            }
            pos += step;
        }
    }

    if !has_api || !has_info {
        return Err("Library is not a valid libretro core (missing retro_api_version)".into());
    }
    Ok(())
}

pub fn parse_info_text(text: &str) -> InfoMeta {
    let mut meta = InfoMeta {
        corename: None,
        display_name: None,
        display_version: None,
        extensions: Vec::new(),
    };
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim();
        let v = v.trim().trim_matches('"').trim();
        if v.is_empty() {
            continue;
        }
        match k {
            "corename" => meta.corename = Some(v.to_string()),
            "display_name" => meta.display_name = Some(v.to_string()),
            "display_version" => meta.display_version = Some(v.to_string()),
            "supported_extensions" => {
                meta.extensions = v
                    .split('|')
                    .map(|e| e.trim().trim_start_matches('.').to_ascii_lowercase())
                    .filter(|e| !e.is_empty())
                    .collect();
            }
            _ => {}
        }
    }
    meta
}

/// Infers matching unslot `Platform`s generically from `.info` extensions or filename/repo tokens.
pub fn infer_platforms(
    info: Option<&InfoMeta>,
    file_name: &str,
    repo: Option<&str>,
) -> Vec<Platform> {
    const GENERIC_EXTS: &[&str] = &[
        "bin", "rom", "iso", "cue", "chd", "m3u", "zip", "7z", "img", "ccd", "toc", "pbp", "cso",
        "elf", "exe", "com", "bat", "dsk", "tap", "tzx", "cas", "wav",
    ];
    let mut out = Vec::new();
    if let Some(meta) = info {
        let specific: Vec<&str> = meta
            .extensions
            .iter()
            .map(String::as_str)
            .filter(|e| !GENERIC_EXTS.contains(e))
            .collect();
        for p in Platform::ALL {
            if matches!(p, Platform::Apps | Platform::Ports) {
                continue;
            }
            if p.spec()
                .extensions
                .iter()
                .any(|ext| specific.contains(&ext.to_ascii_lowercase().as_str()))
            {
                out.push(p);
            }
        }
        if !out.is_empty() {
            return out;
        }
    }

    // Fallback: match clear tokens in filename or repo name against Platform folder/short names.
    let hay = format!(
        "{} {}",
        file_name.to_ascii_lowercase(),
        repo.unwrap_or("").to_ascii_lowercase()
    );
    let tokens: Vec<&str> = hay
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    for p in Platform::ALL {
        if matches!(p, Platform::Apps | Platform::Ports) {
            continue;
        }
        let dir = p.dir_name().to_ascii_lowercase();
        let short = p.short_name().to_ascii_lowercase();
        if tokens.iter().any(|t| *t == dir || *t == short) || (dir.len() >= 3 && hay.contains(&dir))
        {
            out.push(p);
        }
    }
    out
}

pub fn sanitize_core_id(file_name: &str) -> String {
    let base = file_name
        .rsplit('/')
        .next()
        .unwrap_or(file_name)
        .trim_end_matches(".so");
    let stem = base
        .strip_suffix("_libretro")
        .or_else(|| base.strip_suffix("-libretro"))
        .unwrap_or(base);
    let id: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if id.is_empty() {
        "custom_core".into()
    } else {
        id
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Extracts and validates an aarch64 Linux libretro `.so` from a raw `.so`, `.zip`, or `.tar.gz`/`.tgz`.
pub fn extract_core_from_bytes(
    filename: &str,
    bytes: &[u8],
    repo_hint: Option<&str>,
) -> Result<ExtractedCore, String> {
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err("Archive is too large (max 64 MB)".into());
    }
    let lower = filename.to_ascii_lowercase();
    let entries: Vec<(String, Vec<u8>)> = if lower.ends_with(".so") || bytes.starts_with(b"\x7fELF")
    {
        let name = filename
            .rsplit('/')
            .next()
            .unwrap_or("core_libretro.so")
            .to_string();
        vec![(name, bytes.to_vec())]
    } else if lower.ends_with(".zip") || bytes.starts_with(b"PK\x03\x04") {
        extract_zip_entries(bytes)?
    } else if lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || bytes.starts_with(&[0x1f, 0x8b])
    {
        extract_targz_entries(bytes)?
    } else {
        return Err("Unsupported file type (expected .so, .zip, or .tar.gz)".into());
    };

    let mut infos: Vec<(String, InfoMeta)> = Vec::new();
    for (name, data) in &entries {
        if name.to_ascii_lowercase().ends_with(".info") {
            if let Ok(text) = std::str::from_utf8(data) {
                infos.push((name.clone(), parse_info_text(text)));
            }
        }
    }

    let mut last_err = "No libretro .so file found inside archive".to_string();
    for (name, data) in entries {
        if !name.to_ascii_lowercase().ends_with(".so") {
            continue;
        }
        match validate_libretro_elf(&data) {
            Ok(()) => {
                let base_name = name.rsplit('/').next().unwrap_or(&name).to_string();
                let id = sanitize_core_id(&base_name);
                let file_name = format!("{id}_libretro.so");
                let matched_info = infos
                    .iter()
                    .find(|(in_name, _)| sanitize_core_id(in_name.trim_end_matches(".info")) == id)
                    .or_else(|| infos.first())
                    .map(|(_, m)| m);
                let display_name = matched_info
                    .and_then(|m| m.corename.clone())
                    .unwrap_or_else(|| id.clone());
                let version = matched_info.and_then(|m| m.display_version.clone());
                let inferred_platforms = infer_platforms(matched_info, &base_name, repo_hint);
                let sha256 = sha256_hex(&data);
                return Ok(ExtractedCore {
                    id,
                    name: display_name,
                    file_name,
                    so_bytes: data,
                    sha256,
                    version,
                    inferred_platforms,
                });
            }
            Err(e) => last_err = format!("{name}: {e}"),
        }
    }
    Err(last_err)
}

/// Pure-Rust ZIP central-directory extractor for `.so` and `.info` entries (reuses `miniz_oxide`).
fn extract_zip_entries(buf: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let eocd = (0..=buf.len().saturating_sub(22))
        .rev()
        .take(65_558)
        .find(|&i| buf.get(i..i + 4) == Some(b"PK\x05\x06"))
        .ok_or("Not a valid ZIP archive")?;
    let u16_at = |off: usize| -> Result<u16, String> {
        Ok(u16::from_le_bytes(
            buf.get(off..off + 2)
                .ok_or("Truncated ZIP")?
                .try_into()
                .unwrap(),
        ))
    };
    let u32_at = |off: usize| -> Result<u32, String> {
        Ok(u32::from_le_bytes(
            buf.get(off..off + 4)
                .ok_or("Truncated ZIP")?
                .try_into()
                .unwrap(),
        ))
    };
    let count = u16_at(eocd + 10)? as usize;
    let cd_off = u32_at(eocd + 16)? as usize;
    let mut pos = cd_off;
    let mut out = Vec::new();
    for _ in 0..count {
        if buf.get(pos..pos + 4) != Some(b"PK\x01\x02") {
            return Err("Corrupt ZIP central directory".into());
        }
        let method = u16_at(pos + 10)?;
        let comp_size = u32_at(pos + 20)? as usize;
        let name_len = u16_at(pos + 28)? as usize;
        let extra_len = u16_at(pos + 30)? as usize;
        let comment_len = u16_at(pos + 32)? as usize;
        let local_off = u32_at(pos + 42)? as usize;
        let name = std::str::from_utf8(
            buf.get(pos + 46..pos + 46 + name_len)
                .ok_or("Bad ZIP name")?,
        )
        .map_err(|_| "Non-UTF8 ZIP entry")?
        .to_string();
        pos += 46 + name_len + extra_len + comment_len;

        let lower = name.to_ascii_lowercase();
        if name.ends_with('/') || !(lower.ends_with(".so") || lower.ends_with(".info")) {
            continue;
        }
        if buf.get(local_off..local_off + 4) != Some(b"PK\x03\x04") {
            return Err("Corrupt ZIP local header".into());
        }
        let l_name = u16_at(local_off + 26)? as usize;
        let l_extra = u16_at(local_off + 28)? as usize;
        let data_start = local_off + 30 + l_name + l_extra;
        let raw = buf
            .get(data_start..data_start.saturating_add(comp_size))
            .ok_or("Truncated ZIP entry data")?;
        let data = match method {
            0 => raw.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(raw, MAX_SO_BYTES)
                .map_err(|e| format!("ZIP deflate error: {e:?}"))?,
            m => return Err(format!("Unsupported ZIP compression method {m}")),
        };
        out.push((name, data));
    }
    Ok(out)
}

/// Pure-Rust `.tar.gz` / `.tgz` extractor for `.so` and `.info` entries.
fn extract_targz_entries(gz: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if gz.len() < 18 || gz[0] != 0x1f || gz[1] != 0x8b || gz[2] != 8 {
        return Err("Not a valid gzip archive".into());
    }
    let flg = gz[3];
    let mut i = 10usize;
    if flg & 0x04 != 0 {
        if i + 2 > gz.len() {
            return Err("Truncated gzip header".into());
        }
        let xlen = u16::from_le_bytes([gz[i], gz[i + 1]]) as usize;
        i += 2 + xlen;
    }
    if flg & 0x08 != 0 {
        while i < gz.len() && gz[i] != 0 {
            i += 1;
        }
        i += 1;
    }
    if flg & 0x10 != 0 {
        while i < gz.len() && gz[i] != 0 {
            i += 1;
        }
        i += 1;
    }
    if flg & 0x02 != 0 {
        i += 2;
    }
    if i >= gz.len().saturating_sub(8) {
        return Err("Truncated gzip stream".into());
    }
    let tar =
        miniz_oxide::inflate::decompress_to_vec_with_limit(&gz[i..gz.len() - 8], MAX_ARCHIVE_BYTES)
            .map_err(|e| format!("gzip decompression failed: {e:?}"))?;

    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos + 512 <= tar.len() {
        let hdr = &tar[pos..pos + 512];
        if hdr.iter().all(|&b| b == 0) {
            break;
        }
        let name_end = hdr[0..100].iter().position(|&b| b == 0).unwrap_or(100);
        let name = String::from_utf8_lossy(&hdr[0..name_end]).to_string();
        let size_str = std::str::from_utf8(&hdr[124..136])
            .unwrap_or("0")
            .trim_matches(|c: char| c == '\0' || c == ' ');
        let size = usize::from_str_radix(size_str, 8).unwrap_or(0);
        pos += 512;
        if pos.saturating_add(size) > tar.len() {
            break;
        }
        let lower = name.to_ascii_lowercase();
        if (lower.ends_with(".so") || lower.ends_with(".info")) && size <= MAX_SO_BYTES {
            out.push((name, tar[pos..pos + size].to_vec()));
        }
        pos += size.div_ceil(512) * 512;
    }
    Ok(out)
}

#[derive(Clone, Debug)]
struct ReleaseAsset {
    name: String,
    url: String,
    size: u64,
}

/// Ranks release assets generically to pick ARM64 Linux libretro candidates first, without
/// hardcoding any repository's naming convention.
fn rank_release_assets(assets: &[ReleaseAsset]) -> Vec<ReleaseAsset> {
    const REJECT: &[&str] = &[
        "android", "apk", "windows", "win32", "win64", ".exe", ".dll", "macos", "darwin", "osx",
        ".dylib", ".dmg", "appimage", "x86_64", "amd64", "x64", "i686", "i386", "armv7", "armhf",
        "armeabi", "3ds", "vita", "switch", "wii", "ps3", "ps2", "xbox", "shaders", "bios",
        "source", "src", ".deb", ".rpm", ".flatpak",
    ];
    let mut scored: Vec<(i32, ReleaseAsset)> = Vec::new();
    for a in assets {
        let lower = a.name.to_ascii_lowercase();
        let ok_ext = lower.ends_with(".so")
            || lower.ends_with(".zip")
            || lower.ends_with(".tar.gz")
            || lower.ends_with(".tgz");
        if !ok_ext || a.size == 0 || a.size as usize > MAX_ARCHIVE_BYTES {
            continue;
        }
        if REJECT.iter().any(|bad| lower.contains(bad)) {
            continue;
        }
        let mut score = 0i32;
        if lower.contains("aarch64") || lower.contains("arm64") {
            score += 50;
        }
        if lower.contains("libretro") {
            score += 30;
        }
        if lower.contains("linux") {
            score += 20;
        }
        if lower.ends_with(".so") {
            score += 25;
        }
        scored.push((score, a.clone()));
    }
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.size.cmp(&b.1.size)));
    scored.into_iter().map(|(_, a)| a).collect()
}

fn curl_bytes(url: &str, accept_json: bool) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("curl");
    cmd.args([
        "-fsSL",
        "--connect-timeout",
        "10",
        "--max-time",
        "60",
        "-A",
        "unslot",
    ]);
    if accept_json {
        cmd.args(["-H", "Accept: application/vnd.github+json"]);
    }
    cmd.arg(url);
    let out = cmd
        .output()
        .map_err(|e| format!("Could not run curl: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        let msg = err.lines().last().unwrap_or("request failed").trim();
        return Err(format!("GitHub request failed: {msg}"));
    }
    Ok(out.stdout)
}

fn fetch_release_json(spec: &GitHubSpec) -> Result<serde_json::Value, String> {
    if let Some(tag) = &spec.tag {
        let url = format!(
            "https://api.github.com/repos/{}/{}/releases/tags/{tag}",
            spec.owner, spec.repo
        );
        let body = curl_bytes(&url, true)?;
        return serde_json::from_slice(&body).map_err(|_| "Could not read GitHub release".into());
    }
    let latest_url = format!(
        "https://api.github.com/repos/{}/{}/releases/latest",
        spec.owner, spec.repo
    );
    if let Ok(body) = curl_bytes(&latest_url, true) {
        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&body) {
            if val["assets"].as_array().is_some_and(|a| !a.is_empty()) {
                return Ok(val);
            }
        }
    }
    // Fallback to /releases (catches repos that only publish prereleases or have assets on an older tag).
    let list_url = format!(
        "https://api.github.com/repos/{}/{}/releases?per_page=5",
        spec.owner, spec.repo
    );
    let body = curl_bytes(&list_url, true)?;
    let arr: Vec<serde_json::Value> =
        serde_json::from_slice(&body).map_err(|_| "No GitHub releases found".to_string())?;
    arr.into_iter()
        .find(|r| {
            !r["draft"].as_bool().unwrap_or(false)
                && r["assets"].as_array().is_some_and(|a| !a.is_empty())
        })
        .ok_or_else(|| format!("{} has no releases with downloadable assets", spec.slug()))
}

/// Inspects a GitHub repository's releases and confirms a genuine ARM64 Linux libretro core exists.
pub fn inspect_github(raw: &str) -> Result<GitHubInspection, String> {
    let spec = parse_github_spec(raw)?;
    let release = fetch_release_json(&spec)?;
    let tag = release["tag_name"].as_str().unwrap_or("latest").to_string();
    let assets: Vec<ReleaseAsset> = release["assets"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|a| {
                    Some(ReleaseAsset {
                        name: a["name"].as_str()?.to_string(),
                        url: a["browser_download_url"].as_str()?.to_string(),
                        size: a["size"].as_u64().unwrap_or(0),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    let candidates = rank_release_assets(&assets);
    if candidates.is_empty() {
        return Err(format!(
            "{} ({tag}) has no Linux aarch64 core assets (.so/.zip/.tar.gz)",
            spec.slug()
        ));
    }

    let mut last_err = format!(
        "No valid ARM64 libretro core found in {} ({tag})",
        spec.slug()
    );
    for asset in candidates.into_iter().take(3) {
        let bytes = match curl_bytes(&asset.url, false) {
            Ok(b) => b,
            Err(e) => {
                last_err = e;
                continue;
            }
        };
        match extract_core_from_bytes(&asset.name, &bytes, Some(&spec.slug())) {
            Ok(core) => {
                return Ok(GitHubInspection {
                    repo: spec.slug(),
                    tag,
                    asset_name: asset.name,
                    core,
                });
            }
            Err(e) => {
                last_err = format!("{}: {e}", asset.name);
            }
        }
    }
    Err(last_err)
}

/// Validates on-device dynamic linker compatibility, installs `extracted` into `<root>/Cores/`,
/// and registers it in `Cores/custom.tsv`.
pub fn install_custom_core(
    root: &Path,
    extracted: &ExtractedCore,
    platforms: Vec<Platform>,
    repo: Option<String>,
    tag: Option<String>,
) -> Result<CustomCore, String> {
    if platforms.is_empty() {
        return Err("Pick at least one system for this core".into());
    }
    let dir = root.join(CORES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create Cores/: {e}"))?;
    let dest = dir.join(&extracted.file_name);
    let tmp = dir.join(format!(".{}.part", extracted.file_name));
    std::fs::write(&tmp, &extracted.so_bytes).map_err(|e| format!("Could not write core: {e}"))?;

    if let Some(missing) = crate::core_downloads::missing_here(&tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "Needs {missing}, which this handheld's firmware does not have"
        ));
    }
    std::fs::rename(&tmp, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not install core: {e}")
    })?;

    let custom = CustomCore {
        id: extracted.id.clone(),
        name: extracted.name.clone(),
        file: extracted.file_name.clone(),
        platforms,
        repo,
        tag,
        sha256: extracted.sha256.clone(),
    };
    upsert_custom_core(root, custom.clone())
        .map_err(|e| format!("Could not save custom cores: {e}"))?;
    Ok(custom)
}

/// Downloads and installs a curated built-in GitHub-sourced core (like `Core::Armgba`) directly
/// into `<root>/Cores/<core>_libretro.so`, returning its verified SHA-256.
pub fn install_builtin_github_core(root: &Path, core: Core) -> Result<String, String> {
    let (repo, tag) = core
        .github_release()
        .ok_or_else(|| format!("{} has no GitHub release source", core.text()))?;
    let spec_str = format!("{repo}@{tag}");
    let inspected = inspect_github(&spec_str)?;
    let dir = root.join(CORES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create Cores/: {e}"))?;
    let dest = dir.join(core.file_name());
    let tmp = dir.join(format!(".{}.part", core.file_name()));
    std::fs::write(&tmp, &inspected.core.so_bytes)
        .map_err(|e| format!("Could not write core: {e}"))?;
    if let Some(missing) = crate::core_downloads::missing_here(&tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!(
            "Needs {missing}, which this handheld's firmware does not have"
        ));
    }
    std::fs::rename(&tmp, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Could not install core: {e}")
    })?;
    Ok(inspected.core.sha256)
}

#[allow(dead_code)]
fn _keep_read_import(_: &mut dyn Read) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_github_urls_and_handles() {
        assert_eq!(
            parse_github_spec("Arqulation/arqGBA").unwrap(),
            GitHubSpec {
                owner: "Arqulation".into(),
                repo: "arqGBA".into(),
                tag: None
            }
        );
        assert_eq!(
            parse_github_spec("https://github.com/Arqulation/arqGBA/releases/tag/v2.1.1").unwrap(),
            GitHubSpec {
                owner: "Arqulation".into(),
                repo: "arqGBA".into(),
                tag: Some("v2.1.1".into())
            }
        );
        assert_eq!(
            parse_github_spec("github.com/foo/bar.git").unwrap().slug(),
            "foo/bar"
        );
        assert!(parse_github_spec("not-a-repo").is_err());
    }

    #[test]
    fn ranks_aarch64_linux_assets_ahead_of_android_and_x86() {
        let assets = vec![
            ReleaseAsset {
                name: "armGBA-2.1.1-android-arm64-v8a.zip".into(),
                url: "u1".into(),
                size: 500_000,
            },
            ReleaseAsset {
                name: "armGBA-2.1.1-x86_64.zip".into(),
                url: "u2".into(),
                size: 500_000,
            },
            ReleaseAsset {
                name: "armGBA-2.1.1-aarch64.AppImage".into(),
                url: "u3".into(),
                size: 2_000_000,
            },
            ReleaseAsset {
                name: "armGBA-2.1.1-aarch64.zip".into(),
                url: "u4".into(),
                size: 599_000,
            },
        ];
        let ranked = rank_release_assets(&assets);
        assert_eq!(ranked.len(), 1);
        assert_eq!(ranked[0].name, "armGBA-2.1.1-aarch64.zip");
    }

    #[test]
    fn infers_platforms_from_libretro_info_extensions() {
        let info = parse_info_text(
            "corename = \"armGBA\"\nsupported_extensions = \"gba|bin|gb|gbc|duck\"\n",
        );
        let plats = infer_platforms(Some(&info), "armgba_libretro.so", None);
        assert!(plats.contains(&Platform::Gba));
        assert!(plats.contains(&Platform::Gb));
        assert!(plats.contains(&Platform::Gbc));
        assert!(plats.contains(&Platform::MegaDuck));
    }

    #[test]
    fn validates_real_aarch64_libretro_elf_and_rejects_bad_bytes() {
        assert!(validate_libretro_elf(b"not an elf").is_err());
        // Validate against a minimal synthetic ELF64 aarch64 shared library exporting both symbols.
        let mut elf = vec![0u8; 64 + 64 * 3 + 24 * 3 + 64];
        elf[0..4].copy_from_slice(b"\x7fELF");
        elf[4] = 2; // 64-bit
        elf[5] = 1; // LE
        elf[16..18].copy_from_slice(&3u16.to_le_bytes()); // ET_DYN
        elf[18..20].copy_from_slice(&183u16.to_le_bytes()); // EM_AARCH64
        let shoff = 64u64;
        elf[40..48].copy_from_slice(&shoff.to_le_bytes());
        elf[58..60].copy_from_slice(&64u16.to_le_bytes());
        elf[60..62].copy_from_slice(&3u16.to_le_bytes());

        let dynsym_off = (64 + 64 * 3) as usize;
        let strtab_off = dynsym_off + 24 * 3;
        let strtab = b"\0retro_api_version\0retro_get_system_info\0";
        elf[strtab_off..strtab_off + strtab.len()].copy_from_slice(strtab);

        // Section 1: SHT_DYNSYM (11), linked to Section 2
        let s1 = 64 + 64;
        elf[s1 + 4..s1 + 8].copy_from_slice(&11u32.to_le_bytes());
        elf[s1 + 24..s1 + 32].copy_from_slice(&(dynsym_off as u64).to_le_bytes());
        elf[s1 + 32..s1 + 40].copy_from_slice(&(72u64).to_le_bytes());
        elf[s1 + 40..s1 + 44].copy_from_slice(&2u32.to_le_bytes());
        elf[s1 + 56..s1 + 64].copy_from_slice(&24u64.to_le_bytes());

        // Section 2: SHT_STRTAB (3)
        let s2 = 64 + 128;
        elf[s2 + 4..s2 + 8].copy_from_slice(&3u32.to_le_bytes());
        elf[s2 + 24..s2 + 32].copy_from_slice(&(strtab_off as u64).to_le_bytes());
        elf[s2 + 32..s2 + 40].copy_from_slice(&(strtab.len() as u64).to_le_bytes());

        // Symbol 1: retro_api_version (offset 1, shndx 1)
        let sym1 = dynsym_off + 24;
        elf[sym1..sym1 + 4].copy_from_slice(&1u32.to_le_bytes());
        elf[sym1 + 6..sym1 + 8].copy_from_slice(&1u16.to_le_bytes());
        // Symbol 2: retro_get_system_info (offset 19, shndx 1)
        let sym2 = dynsym_off + 48;
        elf[sym2..sym2 + 4].copy_from_slice(&19u32.to_le_bytes());
        elf[sym2 + 6..sym2 + 8].copy_from_slice(&1u16.to_le_bytes());

        assert!(validate_libretro_elf(&elf).is_ok());

        // Flip e_machine to x86_64 (62) -> rejected
        elf[18..20].copy_from_slice(&62u16.to_le_bytes());
        assert!(validate_libretro_elf(&elf).is_err());
    }
}
