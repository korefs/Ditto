//! A forma de onda pertence à visualização. O player continua responsável pelo áudio e pelo tempo.
use eframe::egui;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};

#[derive(Default)]
pub struct Waveform {
    path: Option<PathBuf>,
    request: Option<Receiver<Option<Vec<f32>>>>,
    values: Option<Vec<f32>>,
}

impl Waveform {
    // A leitura não bloqueia o desenho nem a captura. Trocar de item descarta a resposta antiga.
    pub fn for_audio(&mut self, ctx: &egui::Context, path: &Path) -> Option<&[f32]> {
        if self.path.as_deref() != Some(path) {
            let path = path.to_path_buf();
            let wake = ctx.clone();
            let (tx, rx) = mpsc::channel();
            self.path = Some(path.clone());
            self.values = None;
            self.request = Some(rx);
            std::thread::spawn(move || {
                let data = std::fs::File::open(path).ok().and_then(|mut f| peaks(&mut f));
                if tx.send(data).is_ok() {
                    wake.request_repaint();
                }
            });
        }
        if let Some(rx) = &self.request
            && let Ok(values) = rx.try_recv()
        {
            self.values = values;
            self.request = None;
        }
        self.values.as_deref()
    }
}

// Lê apenas o WAV mono PCM de 16 bits produzido pelo Ditto. O custo é limitado mesmo com horas de áudio.
// Para outros formatos fica a linha do tempo com as marcas dos parágrafos.
fn peaks(input: &mut (impl Read + Seek)) -> Option<Vec<f32>> {
    let mut header = [0; 44];
    input.read_exact(&mut header).ok()?;
    if &header[..4] != b"RIFF" || &header[8..16] != b"WAVEfmt " || header[20..24] != [1, 0, 1, 0] || header[34..36] != [16, 0] || &header[36..40] != b"data" {
        return None;
    }
    let samples = u32::from_le_bytes(header[40..44].try_into().ok()?) as u64 / 2;
    if samples == 0 {
        return None;
    }
    let bins = samples.min(320);
    let mut out = Vec::with_capacity(bins as usize);
    let mut buf = [0; 2048];
    for i in 0..bins {
        let start = i * samples / bins;
        let size = (((i + 1) * samples / bins - start) as usize * 2).min(buf.len());
        input.seek(SeekFrom::Start(44 + start * 2)).ok()?;
        input.read_exact(&mut buf[..size]).ok()?;
        let peak = buf[..size].chunks_exact(2).map(|x| i16::from_le_bytes([x[0], x[1]]).unsigned_abs()).max()?;
        out.push((peak as f32 / 32768.).sqrt());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shows_real_peaks_and_skips_invalid_audio() {
        let mut header = [0; 44];
        header[..4].copy_from_slice(b"RIFF");
        header[8..16].copy_from_slice(b"WAVEfmt ");
        header[20..24].copy_from_slice(&[1, 0, 1, 0]);
        header[34] = 16;
        header[36..40].copy_from_slice(b"data");
        header[40..44].copy_from_slice(&1280u32.to_le_bytes());
        let mut data = header.to_vec();
        data.resize(44 + 1280, 0);
        data[46..48].copy_from_slice(&i16::MIN.to_le_bytes());
        let result = peaks(&mut std::io::Cursor::new(&data)).unwrap();
        assert_eq!(result.len(), 320);
        assert_eq!(result[0], 1.);
        assert_eq!(result[1], 0.);
        assert!(peaks(&mut std::io::Cursor::new(&data[..70])).is_none());
        data[20] = 3;
        assert!(peaks(&mut std::io::Cursor::new(&data)).is_none());
    }
}
