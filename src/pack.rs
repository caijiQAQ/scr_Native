#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"C2NDAT1\0";
const INDEX_SEED: u64 = 0x6a09_e667_f3bc_c908;
const DATA_SEED: u64 = 0xbb67_ae85_84ca_a73b;

fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn xor(buf: &mut [u8], pos: u64, seed: u64) {
    let mut block = u64::MAX;
    let mut key = 0u64;
    for (i, b) in buf.iter_mut().enumerate() {
        let p = pos + i as u64;
        if p >> 3 != block {
            block = p >> 3;
            key = mix(seed ^ block);
        }
        *b ^= (key >> ((p & 7) * 8)) as u8;
    }
}

pub fn key_of(rel: &str) -> String {
    let s = rel.replace('\\', "/");
    let s = s.trim_start_matches("./").trim_start_matches('/');
    s.to_lowercase()
}

pub fn is_turbowarp_html(html: &str) -> bool {
    const MARKER: &[u8] = b"scaffolding";
    html.contains("scaffolding")
        || html
            .as_bytes()
            .windows(MARKER.len())
            .any(|part| part.eq_ignore_ascii_case(MARKER))
}

pub fn is_html_path(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
}

pub fn validate_entry(has_c2_runtime: bool, html: Option<String>) -> io::Result<String> {
    html.filter(|text| !has_c2_runtime && is_turbowarp_html(text))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected a TurboWarp SCR export; Construct 2 and ordinary HTML are not supported",
            )
        })
}

pub struct Pack {
    file: RefCell<File>,
    data_start: u64,
    entries: HashMap<String, (u64, u64)>,
}

impl Pack {
    pub fn open(path: &Path) -> io::Result<Pack> {
        let bad = || io::Error::new(io::ErrorKind::InvalidData, "invalid pack");
        let mut f = File::open(path)?;
        let mut head = [0u8; 12];
        f.read_exact(&mut head)?;
        if &head[..8] != MAGIC {
            return Err(bad());
        }
        let len = u32::from_le_bytes([head[8], head[9], head[10], head[11]]) as usize;
        let mut idx = vec![0u8; len];
        f.read_exact(&mut idx)?;
        xor(&mut idx, 0, INDEX_SEED);
        let mut entries = HashMap::new();
        let mut p = 0usize;
        while p < idx.len() {
            let nl =
                u16::from_le_bytes(idx.get(p..p + 2).ok_or_else(bad)?.try_into().unwrap()) as usize;
            p += 2;
            let name = String::from_utf8_lossy(idx.get(p..p + nl).ok_or_else(bad)?).into_owned();
            p += nl;
            let off = u64::from_le_bytes(idx.get(p..p + 8).ok_or_else(bad)?.try_into().unwrap());
            let size =
                u64::from_le_bytes(idx.get(p + 8..p + 16).ok_or_else(bad)?.try_into().unwrap());
            p += 16;
            entries.insert(name, (off, size));
        }
        Ok(Pack {
            file: RefCell::new(f),
            data_start: 12 + len as u64,
            entries,
        })
    }

    pub fn contains(&self, rel: &str) -> bool {
        self.entries.contains_key(&key_of(rel))
    }

    pub fn read(&self, rel: &str) -> Option<Vec<u8>> {
        let &(off, size) = self.entries.get(&key_of(rel))?;
        let mut f = self.file.borrow_mut();
        f.seek(SeekFrom::Start(self.data_start + off)).ok()?;
        let mut buf = vec![0u8; size as usize];
        f.read_exact(&mut buf).ok()?;
        xor(&mut buf, off, DATA_SEED);
        Some(buf)
    }
}

fn collect(dir: &Path, base: &Path, out: &mut Vec<(String, PathBuf)>) -> io::Result<()> {
    let mut items: Vec<_> = std::fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    items.sort_by_key(|e| e.file_name());
    for e in items {
        let p = e.path();
        if p.is_dir() {
            collect(&p, base, out)?;
        } else if p.is_file() {
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().into_owned();
            out.push((key_of(&rel), p));
        }
    }
    Ok(())
}

pub fn write(input: &Path, out: &Path) -> io::Result<usize> {
    let invalid = |message| io::Error::new(io::ErrorKind::InvalidInput, message);
    let source = input.canonicalize()?;
    let mut files = Vec::new();
    if source.is_dir() {
        validate_entry(
            source.join("c2runtime.js").is_file(),
            std::fs::read_to_string(source.join("index.html")).ok(),
        )?;
        collect(&source, &source, &mut files)?;
        if let Ok(existing) = out.canonicalize() {
            if let Some(index) = files.iter().position(|(_, path)| path == &existing) {
                let mut header = [0; MAGIC.len()];
                if File::open(&existing)?.read_exact(&mut header).is_err() || &header != MAGIC {
                    return Err(invalid("输出文件不能覆盖现有导出资源"));
                }
                files.remove(index);
            }
        }
    } else if is_html_path(input) {
        let html = validate_entry(false, Some(std::fs::read_to_string(&source)?))?;
        if html.contains("<script src=\"script.js\"") {
            return Err(invalid(
                "多文件导出请指定解压后的整个文件夹，不要单独打包入口 HTML",
            ));
        }
        if out.canonicalize().is_ok_and(|existing| existing == source) {
            return Err(invalid("输出文件不能覆盖输入 HTML"));
        }
        files.push(("index.html".to_string(), source));
    } else {
        return Err(invalid(
            "请选择 TurboWarp 导出文件夹或单文件 HTML（ZIP 请先解压）",
        ));
    }
    write_entries(&files, out)
}

fn write_entries(files: &[(String, PathBuf)], out: &Path) -> io::Result<usize> {
    let mut idx = Vec::new();
    let mut off = 0u64;
    for (name, p) in files {
        let size = std::fs::metadata(p)?.len();
        idx.extend_from_slice(&(name.len() as u16).to_le_bytes());
        idx.extend_from_slice(name.as_bytes());
        idx.extend_from_slice(&off.to_le_bytes());
        idx.extend_from_slice(&size.to_le_bytes());
        off += size;
    }
    xor(&mut idx, 0, INDEX_SEED);
    let mut f = io::BufWriter::new(File::create(out)?);
    f.write_all(MAGIC)?;
    f.write_all(&(idx.len() as u32).to_le_bytes())?;
    f.write_all(&idx)?;
    let mut off = 0u64;
    for (_, p) in files {
        let mut d = std::fs::read(p)?;
        xor(&mut d, off, DATA_SEED);
        f.write_all(&d)?;
        off += d.len() as u64;
    }
    f.flush()?;
    Ok(files.len())
}
