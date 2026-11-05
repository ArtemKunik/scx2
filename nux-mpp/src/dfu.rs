//! Parser for NUX's `NUX DFU` firmware container.
//!
//! V3.0.5 layout, verified against MP3_OR/MP3_CT:
//!   0x000  "NUX DFU" + version + total size + format + id + product string
//!   0x214  build date, 8 ASCII bytes (e.g. "20240812")
//!   0x224  section table: [tag;4][size u32][offset u32], TEXT/BINA/EXTR
//!   BINA   the actual image, itself:
//!            +0x000  0x21C-byte image header
//!            +0x21C  N x 540-byte pages: 28-byte header + 512 bytes data
//!
//! The 28-byte page header is:
//!   [section id:1][00 00 04:3][zero:8][page index:4 BE][zero:12]
//! There is no per-page checksum in the images we inspected.

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

pub const PAGE_HEADER: usize = 28;
pub const PAGE_DATA: usize = 512;
pub const PAGE_SIZE: usize = PAGE_HEADER + PAGE_DATA;
pub const BINA_HEADER: usize = 0x21C;

#[derive(Debug, Clone)]
pub struct Section {
    pub tag: String,
    pub size: usize,
    pub offset: usize,
}

#[derive(Debug, Clone)]
pub struct Page {
    pub index: u32,
    pub section: u8,
    pub file_offset: usize,
    pub data_offset: usize,
    pub terminator: bool,
}

#[derive(Debug)]
pub struct NuxDfu {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    pub version: u8,
    pub total_size: u32,
    pub format: u32,
    pub id: u32,
    pub product: String,
    pub date: String,
    pub sections: Vec<Section>,
    pub bina_offset: usize,
    pub bina_size: usize,
    pub pages: Vec<Page>,
}

impl NuxDfu {
    pub fn parse(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let bytes = fs::read(&path).with_context(|| format!("read {}", path.display()))?;
        if bytes.len() < 0x240 {
            bail!("file is too small to be a NUX DFU image");
        }
        if &bytes[0..7] != b"NUX DFU" {
            bail!("not a NUX DFU image (magic is {:?})", &bytes[0..7]);
        }
        let version = bytes[7];
        let total_size = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
        let format = u32::from_le_bytes(bytes[12..16].try_into().unwrap());
        let id = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
        let product = cstr(&bytes, 20, 0x214);
        let date = String::from_utf8_lossy(&bytes[0x214..0x21C]).trim_end_matches('\0').to_string();

        let mut sections = Vec::new();
        let mut off = 0x224;
        while off + 12 <= bytes.len() {
            let tag = &bytes[off..off + 4];
            if !tag.iter().all(|b| b.is_ascii_uppercase()) {
                break;
            }
            let tag = String::from_utf8_lossy(tag).to_string();
            let size = u32::from_le_bytes(bytes[off + 4..off + 8].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(bytes[off + 8..off + 12].try_into().unwrap()) as usize;
            sections.push(Section { tag, size, offset });
            off += 12;
        }

        let bina = sections
            .iter()
            .find(|s| s.tag == "BINA")
            .context("no BINA section in firmware")?
            .clone();
        if bina.offset + bina.size > bytes.len() {
            bail!("BINA section runs past end of file");
        }
        if bina.size < BINA_HEADER {
            bail!("BINA section is smaller than its header");
        }
        let page_area = bina.offset + BINA_HEADER;
        let page_bytes = bina.size - BINA_HEADER;
        if page_bytes % PAGE_SIZE != 0 {
            bail!(
                "page area is not a whole number of {}-byte pages (remainder {})",
                PAGE_SIZE,
                page_bytes % PAGE_SIZE
            );
        }
        let page_count = page_bytes / PAGE_SIZE;
        let mut pages = Vec::with_capacity(page_count);
        for i in 0..page_count {
            let file_offset = page_area + i * PAGE_SIZE;
            let h = &bytes[file_offset..file_offset + PAGE_HEADER];
            let section = h[0];
            let magic_ok = &h[1..4] == [0, 0, 4];
            if !magic_ok {
                bail!(
                    "page {} has unexpected header magic {:02X} {:02X} {:02X}",
                    i,
                    h[1],
                    h[2],
                    h[3]
                );
            }
            let index = u32::from_be_bytes(h[12..16].try_into().unwrap());
            let terminator = index == u32::MAX;
            pages.push(Page {
                index,
                section,
                file_offset,
                data_offset: file_offset + PAGE_HEADER,
                terminator,
            });
        }

        Ok(Self {
            path,
            bytes,
            version,
            total_size,
            format,
            id,
            product,
            date,
            sections,
            bina_offset: bina.offset,
            bina_size: bina.size,
            pages,
        })
    }

    pub fn payload_len(&self) -> usize {
        self.pages.iter().filter(|p| !p.terminator).count() * PAGE_DATA
    }

    /// Concatenate the 512-byte page payloads into the raw flash image.
    pub fn extract_payload(&self, dir: impl AsRef<Path>) -> Result<PathBuf> {
        let dir = dir.as_ref();
        fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
        let mut out = Vec::with_capacity(self.payload_len());
        for page in self.pages.iter().filter(|p| !p.terminator) {
            out.extend_from_slice(&self.bytes[page.data_offset..page.data_offset + PAGE_DATA]);
        }
        let payload = dir.join("payload.bin");
        fs::write(&payload, &out).with_context(|| format!("write {}", payload.display()))?;

        let mut csv = String::from("index,section,file_offset,data_offset,terminator\n");
        for p in &self.pages {
            csv.push_str(&format!(
                "{},{},{:#X},{:#X},{}\n",
                p.index, p.section, p.file_offset, p.data_offset, p.terminator
            ));
        }
        let csv_path = dir.join("pages.csv");
        fs::write(&csv_path, csv).with_context(|| format!("write {}", csv_path.display()))?;
        Ok(payload)
    }

    pub fn summary(&self) -> String {
        let mut s = String::new();
        s.push_str(&format!("file        {}\n", self.path.display()));
        s.push_str(&format!("bytes       {} ({:#X})\n", self.bytes.len(), self.bytes.len()));
        s.push_str(&format!("product     {}\n", self.product));
        s.push_str(&format!("date        {}\n", self.date));
        s.push_str(&format!(
            "header      version={} format={} id={:#010X} total_size={} ({:#X})\n",
            self.version, self.format, self.id, self.total_size, self.total_size
        ));
        s.push_str("sections\n");
        for sec in &self.sections {
            s.push_str(&format!(
                "  {:<4} offset={:#08X} size={} ({:#X})\n",
                sec.tag, sec.offset, sec.size, sec.size
            ));
        }
        s.push_str(&format!(
            "BINA        offset={:#X} size={:#X} page_area={:#X}\n",
            self.bina_offset,
            self.bina_size,
            self.bina_offset + BINA_HEADER
        ));
        s.push_str(&format!(
            "pages       {} total, {} data pages, payload={} bytes ({:.2} MiB)\n",
            self.pages.len(),
            self.pages.len() - self.pages.iter().filter(|p| p.terminator).count(),
            self.payload_len(),
            self.payload_len() as f64 / (1024.0 * 1024.0)
        ));
        let mut sections: Vec<(u8, usize, usize)> = Vec::new();
        for p in self.pages.iter().filter(|p| !p.terminator) {
            match sections.last_mut() {
                Some((id, first, count)) if *id == p.section => *count += 1,
                _ => sections.push((p.section, p.index as usize, 1)),
            }
        }
        s.push_str("page groups (section id, first page, pages)\n");
        for (id, first, count) in sections {
            s.push_str(&format!("  {:<3} first={:<6} pages={}\n", id, first, count));
        }
        if let Some(last) = self.pages.last() {
            s.push_str(&format!(
                "last page   index={} section={} terminator={}\n",
                last.index, last.section, last.terminator
            ));
        }
        s
    }
}

fn cstr(bytes: &[u8], start: usize, end: usize) -> String {
    let end = end.min(bytes.len());
    let slice = &bytes[start..end];
    let n = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..n]).to_string()
}
