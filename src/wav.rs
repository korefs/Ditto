//! O som da gravação em disco (WAV 16 kHz), somando microfone e PC cada um no seu tempo.
use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

pub const RATE: u64 = 16_000;

pub struct Mix {
    file: BufWriter<File>,
    base: u64, // amostras já gravadas
    buf: Vec<f32>,
    header_at: u64,
    pub failed: bool,
}

impl Mix {
    pub fn create(path: &Path) -> std::io::Result<Mix> {
        let mut m = Mix { file: BufWriter::new(File::create(path)?), base: 0, buf: Vec::new(), header_at: 0, failed: false };
        m.header()?;
        Ok(m)
    }

    /// Soma `x` a partir da amostra `at`.
    pub fn add(&mut self, at: u64, x: &[f32]) {
        let late = self.base.saturating_sub(at) as usize;
        let Some(x) = x.get(late..) else { return };
        let from = (at.max(self.base) - self.base) as usize;
        if self.buf.len() < from + x.len() {
            self.buf.resize(from + x.len(), 0.0);
        }
        for (b, x) in self.buf[from..].iter_mut().zip(x) {
            *b += x;
        }
    }

    /// Grava o que todas as fontes já entregaram, até a amostra `to`.
    pub fn flush(&mut self, to: u64) {
        let n = (to.saturating_sub(self.base) as usize).min(self.buf.len());
        let bytes: Vec<u8> = self.buf.drain(..n).flat_map(|x| ((x.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        self.base += n as u64;
        let mut r = self.file.write_all(&bytes);
        // de vez em quando o cabeçalho: se faltar luz, o arquivo ainda abre
        if self.base >= self.header_at + 5 * RATE {
            r = r.and_then(|_| self.header());
        }
        self.failed |= r.is_err();
    }

    pub fn finish(mut self) -> bool {
        self.flush(u64::MAX);
        self.header().is_ok() && !self.failed
    }

    fn header(&mut self) -> std::io::Result<()> {
        let data = (self.base * 2).min(u32::MAX as u64 - 36) as u32;
        let mut h = Vec::with_capacity(44);
        h.extend(b"RIFF");
        h.extend((36 + data).to_le_bytes());
        h.extend(b"WAVEfmt ");
        h.extend(16u32.to_le_bytes());
        h.extend([1, 0, 1, 0]); // PCM, um canal
        h.extend((RATE as u32).to_le_bytes());
        h.extend((RATE as u32 * 2).to_le_bytes());
        h.extend([2, 0, 16, 0]);
        h.extend(b"data");
        h.extend(data.to_le_bytes());
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&h)?;
        self.file.seek(SeekFrom::End(0))?;
        self.file.flush()?;
        self.header_at = self.base;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixes_each_source_at_its_time() {
        let p = std::env::temp_dir().join(format!("tinyasr-mix-{}.wav", std::process::id()));
        let mut m = Mix::create(&p).unwrap();
        m.add(0, &[0.25; 100]);
        m.add(50, &[0.25; 100]);
        m.flush(80);
        m.add(60, &[0.5; 30]); // atrasado: só o que ainda não foi gravado entra
        assert!(m.finish());
        let b = std::fs::read(&p).unwrap();
        std::fs::remove_file(&p).unwrap();
        let s: Vec<f32> = b[44..].chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32767.0).collect();
        assert_eq!(s.len(), 150);
        assert_eq!(u32::from_le_bytes(b[40..44].try_into().unwrap()), 300);
        for (i, v) in [(10, 0.25), (60, 0.5), (85, 1.0), (95, 0.5), (120, 0.25)] {
            assert!((s[i] - v).abs() < 0.001, "{i}: {}", s[i]);
        }
    }
}
