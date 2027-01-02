//! Minimal zip: enough for a theme, with a limit on everything. Port of `mac/Zip.swift`.
use std::collections::HashMap;
use std::io::Read;

use base::{tr, tr1, trn};

/// Maximum archive size (40 MB), maximum per-file unpacked size (20 MB), maximum entry count (64).
pub const MOST: usize = 40 << 20;
pub const EACH: usize = 20 << 20;
pub const COUNT: usize = 64;

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub method: u16,
    pub crc: u32,
    pub packed: usize,
    pub size: usize,
    pub at: usize,
}

pub struct Zip {
    d: Vec<u8>,
    pub entries: HashMap<String, Entry>,
}

impl Zip {
    pub fn parse(data: Vec<u8>) -> Result<Self, String> {
        let bad = || tr("O arquivo do tema está corrompido ou não é um tema do Discko.").to_string();
        if data.len() < 22 {
            return Err(bad());
        }
        if data.len() > MOST {
            return Err(tr1("O arquivo do tema passa de {} MB.", MOST >> 20));
        }

        let word = |i: usize, n: usize| -> Option<usize> {
            if i.checked_add(n)? > data.len() {
                return None;
            }
            let mut v = 0usize;
            for k in 0..n {
                v |= (data[i + k] as usize) << (8 * k);
            }
            Some(v)
        };

        let start = data.len().saturating_sub(22 + 65535);
        let end = (start..=data.len() - 22)
            .rev()
            .find(|&i| word(i, 4) == Some(0x0605_4b50))
            .ok_or_else(bad)?;

        let n = word(end + 10, 2).ok_or_else(bad)?;
        let cd_size = word(end + 12, 4).ok_or_else(bad)?;
        let mut p = word(end + 16, 4).ok_or_else(bad)?;
        if p.checked_add(cd_size).is_none_or(|e| e > end) {
            return Err(bad());
        }
        if n > COUNT {
            return Err(trn("O tema tem arquivos demais ({}). O limite é {}.", &[n.to_string(), COUNT.to_string()]));
        }

        let mut all: Vec<Entry> = Vec::new();
        let mut total: usize = 0;

        for _ in 0..n {
            if word(p, 4) != Some(0x0201_4b50) {
                return Err(bad());
            }
            let flags = word(p + 8, 2).ok_or_else(bad)? as u16;
            let method = word(p + 10, 2).ok_or_else(bad)? as u16;
            let crc = word(p + 16, 4).ok_or_else(bad)? as u32;
            let packed = word(p + 20, 4).ok_or_else(bad)?;
            let size = word(p + 24, 4).ok_or_else(bad)?;
            let len = word(p + 28, 2).ok_or_else(bad)?;
            let extra = word(p + 30, 2).ok_or_else(bad)?;
            let note = word(p + 32, 2).ok_or_else(bad)?;
            let mode = word(p + 38, 4).ok_or_else(bad)? as u32;
            let at = word(p + 42, 4).ok_or_else(bad)?;
            if p + 46 + len > data.len() {
                return Err(bad());
            }
            let name = std::str::from_utf8(&data[p + 46..p + 46 + len]).map_err(|_| bad())?.to_string();
            p = p.checked_add(46 + len + extra + note).ok_or_else(bad)?;

            if name.starts_with("__MACOSX/") || name.ends_with(".DS_Store") || name.ends_with('/') {
                continue;
            }
            let short = short_name(&name);
            if name.starts_with('/')
                || name.contains('\\')
                || name.contains('\0')
                || name.split('/').any(|s| s == ".." || s == "." || s.is_empty())
            {
                return Err(tr1("O tema tenta gravar fora da pasta dele (“{}”).", short));
            }
            if mode >> 28 == 0xA {
                return Err(tr1("O tema tem um atalho no lugar de um arquivo (“{}”).", short));
            }
            if flags & 1 != 0 || (method != 0 && method != 8) {
                return Err(tr("O arquivo do tema usa senha ou uma compressão que o Discko não lê.").to_string());
            }
            if size > EACH {
                return Err(trn("“{}” passa de {} MB.", &[short, (EACH >> 20).to_string()]));
            }
            total = total.saturating_add(size);
            if total > MOST {
                return Err(tr1("O tema aberto passa de {} MB.", MOST >> 20));
            }
            all.push(Entry { name, method, crc, packed, size, at });
        }

        // Finder compresses the whole folder: drop that single top-level folder
        let mut tops = std::collections::HashSet::new();
        for e in &all {
            let top = e.name.split_once('/').map_or("", |(t, _)| t);
            tops.insert(top.to_string());
        }
        let cut = if tops.len() == 1 {
            let only = tops.iter().next().unwrap();
            if only.is_empty() { 0 } else { only.len() + 1 }
        } else {
            0
        };

        let mut entries = HashMap::new();
        for e in all {
            let k = e.name[cut..].to_string();
            if entries.contains_key(&k) {
                return Err(tr1("O tema tem dois arquivos com o mesmo nome (“{}”).", short_name(&k)));
            }
            entries.insert(k, e);
        }

        Ok(Self { d: data, entries })
    }

    pub fn read(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let Some(e) = self.entries.get(name) else {
            return Ok(None);
        };
        let bad = || tr1("“{}” está corrompido.", name);
        let word = |i: usize, n: usize| -> Option<usize> {
            if i.checked_add(n)? > self.d.len() {
                return None;
            }
            let mut v = 0usize;
            for k in 0..n {
                v |= (self.d[i + k] as usize) << (8 * k);
            }
            Some(v)
        };
        if word(e.at, 4) != Some(0x0403_4b50) {
            return Err(bad());
        }
        let len = word(e.at + 26, 2).ok_or_else(bad)?;
        let extra = word(e.at + 28, 2).ok_or_else(bad)?;
        let from = e.at.checked_add(30 + len + extra).ok_or_else(bad)?;
        let to = from.checked_add(e.packed).ok_or_else(bad)?;
        if to > self.d.len() {
            return Err(bad());
        }
        let raw = &self.d[from..to];

        let out = if e.method == 8 {
            // Read up to `e.size + 1`: if the extra byte is produced, the declared size was a lie.
            let mut decoder = flate2::read::DeflateDecoder::new(raw);
            let mut buf = Vec::with_capacity(e.size.min(1 << 20));
            let mut limited = (&mut decoder).take((e.size + 1) as u64);
            limited.read_to_end(&mut buf).map_err(|_| bad())?;
            buf
        } else {
            raw.to_vec()
        };

        if out.len() != e.size || crc32fast::hash(&out) != e.crc {
            return Err(bad());
        }
        Ok(Some(out))
    }

    /// Writes an uncompressed ZIP: photos are already compressed.
    pub fn pack(files: &[(String, Vec<u8>)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut dir = Vec::new();
        let put = |o: &mut Vec<u8>, v: u32, n: usize| {
            for i in 0..n {
                o.push(((v >> (8 * i)) & 0xff) as u8);
            }
        };
        for (name, body) in files {
            let at = out.len() as u32;
            let nb = name.as_bytes();
            let sum = crc32fast::hash(body);
            let len = body.len() as u32;
            let head = |o: &mut Vec<u8>| {
                for (v, s) in [
                    (20u32, 2),
                    (0x0800, 2),
                    (0, 2),
                    (0, 2),
                    (0x5A21, 2),
                    (sum, 4),
                    (len, 4),
                    (len, 4),
                    (nb.len() as u32, 2),
                    (0, 2),
                ] {
                    put(o, v, s);
                }
            };
            put(&mut out, 0x0403_4b50, 4);
            head(&mut out);
            out.extend_from_slice(nb);
            out.extend_from_slice(body);

            put(&mut dir, 0x0201_4b50, 4);
            put(&mut dir, 20, 2);
            head(&mut dir);
            for (v, s) in [(0, 2), (0, 2), (0, 2), (0, 4), (at, 4)] {
                put(&mut dir, v, s);
            }
            dir.extend_from_slice(nb);
        }
        let at = out.len() as u32;
        let dir_len = dir.len() as u32;
        let count = files.len() as u32;
        out.extend_from_slice(&dir);
        put(&mut out, 0x0605_4b50, 4);
        for (v, s) in [(0, 2), (0, 2), (count, 2), (count, 2), (dir_len, 4), (at, 4), (0, 2)] {
            put(&mut out, v, s);
        }
        out
    }
}

fn short_name(s: &str) -> String {
    s.chars().take(60).collect()
}
