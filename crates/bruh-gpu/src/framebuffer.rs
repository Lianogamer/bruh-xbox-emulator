//! Linearer Software-Framebuffer (Phase-1-Helfer für erste sichtbare Ausgabe).

use std::fs;
use std::io;
use std::path::Path;

/// Einfache RGBA8-Textur (POC, Host-seitig).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Texture {
    pub fn from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> io::Result<Self> {
        let expected = (width as usize) * (height as usize) * 4;
        if pixels.len() != expected {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "RGBA-Textur hat {} Bytes, erwartet {expected}",
                    pixels.len()
                ),
            ));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn solid(width: u32, height: u32, rgba: [u8; 4]) -> Self {
        let mut pixels = Vec::with_capacity((width as usize) * (height as usize) * 4);
        for _ in 0..(width as usize * height as usize) {
            pixels.extend_from_slice(&rgba);
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn checker(width: u32, height: u32, a: [u8; 4], b: [u8; 4], cell: u32) -> Self {
        let mut t = Self::solid(width, height, a);
        let cell = cell.max(1);
        for y in 0..height {
            for x in 0..width {
                let use_b = ((x / cell) + (y / cell)) % 2 == 1;
                if use_b {
                    let off = ((y * width + x) as usize) * 4;
                    t.pixels[off..off + 4].copy_from_slice(&b);
                }
            }
        }
        t
    }

    pub fn sample_nearest(&self, u: f32, v: f32) -> [u8; 4] {
        if self.width == 0 || self.height == 0 || self.pixels.len() < 4 {
            return [0, 0, 0, 0];
        }
        let uu = u.clamp(0.0, 1.0);
        let vv = v.clamp(0.0, 1.0);
        let x = ((uu * (self.width.saturating_sub(1) as f32)).round() as u32).min(self.width - 1);
        let y = ((vv * (self.height.saturating_sub(1) as f32)).round() as u32).min(self.height - 1);
        let off = ((y * self.width + x) as usize) * 4;
        let p = &self.pixels[off..off + 4];
        [p[0], p[1], p[2], p[3]]
    }
}

/// Einfacher RGBA8-Framebuffer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Framebuffer {
    pub width: u32,
    pub height: u32,
    /// RGBA8, row-major, Länge = width * height * 4.
    pub pixels: Vec<u8>,
}

impl Framebuffer {
    pub fn new(width: u32, height: u32, clear: [u8; 4]) -> Self {
        let len = (width as usize) * (height as usize) * 4;
        let mut pixels = Vec::with_capacity(len);
        for _ in 0..(width as usize * height as usize) {
            pixels.extend_from_slice(&clear);
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    pub fn from_rgba(width: u32, height: u32, pixels: Vec<u8>) -> io::Result<Self> {
        let expected = (width as usize) * (height as usize) * 4;
        if pixels.len() != expected {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "RGBA-Puffer hat {} Bytes, erwartet {expected}",
                    pixels.len()
                ),
            ));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn from_scanout(scanout: crate::Scanout, bytes: Vec<u8>) -> io::Result<Self> {
        if scanout.width == 0 || scanout.height == 0 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Scanout-Größe ist 0",
            ));
        }
        let row_bytes = scanout
            .width
            .checked_mul(4)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Pitch-Overflow"))?;
        if scanout.pitch_bytes < row_bytes {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "Pitch zu klein (pitch={}, benötigt mindestens {})",
                    scanout.pitch_bytes, row_bytes
                ),
            ));
        }
        let expected = scanout.byte_len();
        if bytes.len() != expected {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "Scanout-Puffer hat {} Bytes, erwartet {expected}",
                    bytes.len()
                ),
            ));
        }
        if scanout.pitch_bytes == row_bytes {
            return Self::from_rgba(scanout.width, scanout.height, bytes);
        }
        let mut pixels = Vec::with_capacity((row_bytes as usize) * (scanout.height as usize));
        for y in 0..scanout.height as usize {
            let start = y * (scanout.pitch_bytes as usize);
            let end = start + (row_bytes as usize);
            let row = bytes.get(start..end).ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Scanout-Zeile außerhalb des Puffers",
                )
            })?;
            pixels.extend_from_slice(row);
        }
        Self::from_rgba(scanout.width, scanout.height, pixels)
    }

    pub fn put_pixel(&mut self, x: u32, y: u32, rgba: [u8; 4]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let offset = ((y * self.width + x) as usize) * 4;
        self.pixels[offset..offset + 4].copy_from_slice(&rgba);
    }

    pub fn fill_rect(&mut self, x: u32, y: u32, w: u32, h: u32, rgba: [u8; 4]) {
        let x_end = x.saturating_add(w).min(self.width);
        let y_end = y.saturating_add(h).min(self.height);
        for yy in y..y_end {
            for xx in x..x_end {
                self.put_pixel(xx, yy, rgba);
            }
        }
    }

    /// Blittet eine RGBA8-Textur skaliert in ein Zielrechteck (nearest sampling, POC).
    pub fn blit_textured(&mut self, dst_x: u32, dst_y: u32, dst_w: u32, dst_h: u32, tex: &Texture) {
        if dst_w == 0 || dst_h == 0 || tex.width == 0 || tex.height == 0 {
            return;
        }
        let x_end = dst_x.saturating_add(dst_w).min(self.width);
        let y_end = dst_y.saturating_add(dst_h).min(self.height);
        for yy in dst_y..y_end {
            let v = ((yy - dst_y) as f32 + 0.5) / (dst_h as f32);
            for xx in dst_x..x_end {
                let u = ((xx - dst_x) as f32 + 0.5) / (dst_w as f32);
                let rgba = tex.sample_nearest(u, v);
                self.put_pixel(xx, yy, rgba);
            }
        }
    }

    pub fn clear(&mut self, rgba: [u8; 4]) {
        for px in self.pixels.as_chunks_mut::<4>().0 {
            px.copy_from_slice(&rgba);
        }
    }

    /// FNV-1a 64-bit Hash des RGBA-Pixelpuffers (deterministische Golden-Tests).
    pub fn fnv1a64(&self) -> u64 {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in &self.pixels {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h
    }

    /// Erzeugt ein einfaches, deterministisches Testbild (Farbverlauf + BRUH-Balken).
    pub fn test_pattern_bruh(width: u32, height: u32) -> Self {
        let mut fb = Self::new(width, height, [0x10, 0x10, 0x18, 0xff]);
        for y in 0..height {
            for x in 0..width {
                let r = ((x * 255) / width.max(1)) as u8;
                let g = ((y * 255) / height.max(1)) as u8;
                let b = 255u8.saturating_sub(((x + y) * 255 / (width + height).max(1)) as u8);
                fb.put_pixel(x, y, [r, g, b, 0xff]);
            }
        }

        // "BRUH"-Balken (simple blocky logo) in der Mitte.
        let bar_h = (height / 5).max(2);
        let y0 = height.saturating_sub(bar_h * 2);
        let colors = [
            [0xff, 0x4d, 0x4d, 0xff], // B
            [0x4d, 0xff, 0x88, 0xff], // R
            [0x4d, 0xa6, 0xff, 0xff], // U
            [0xff, 0xd2, 0x4d, 0xff], // H
        ];
        let total_w = width.saturating_sub(width / 6);
        let start_x = (width - total_w) / 2;
        let block_w = total_w / 4;
        for (i, color) in colors.iter().enumerate() {
            let x = start_x + (i as u32) * block_w;
            fb.fill_rect(x, y0, block_w.saturating_sub(2), bar_h, *color);
        }
        fb
    }

    /// Schreibt ein PPM (P6) – einfach, ohne externe Abhängigkeiten.
    pub fn write_ppm(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let mut out = Vec::with_capacity(32 + (self.width as usize * self.height as usize * 3));
        out.extend_from_slice(format!("P6\n{} {}\n255\n", self.width, self.height).as_bytes());
        for chunk in self.pixels.as_chunks::<4>().0 {
            out.extend_from_slice(&[chunk[0], chunk[1], chunk[2]]);
        }
        fs::write(path, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_fuellt_mit_farbe() {
        let fb = Framebuffer::new(2, 2, [1, 2, 3, 255]);
        assert_eq!(fb.pixels.len(), 16);
        assert_eq!(&fb.pixels[0..4], &[1, 2, 3, 255]);
        assert_eq!(&fb.pixels[12..16], &[1, 2, 3, 255]);
    }

    #[test]
    fn put_pixel_ignoriert_out_of_bounds() {
        let mut fb = Framebuffer::new(2, 2, [0, 0, 0, 255]);
        fb.put_pixel(9, 9, [255, 0, 0, 255]);
        fb.put_pixel(1, 0, [9, 8, 7, 255]);
        assert_eq!(&fb.pixels[4..8], &[9, 8, 7, 255]);
    }

    #[test]
    fn from_rgba_prueft_laenge() {
        assert!(Framebuffer::from_rgba(2, 2, vec![0; 16]).is_ok());
        assert!(Framebuffer::from_rgba(2, 2, vec![0; 15]).is_err());
    }

    #[test]
    fn test_pattern_bruh_hat_erwartete_groesse_und_balken() {
        let fb = Framebuffer::test_pattern_bruh(64, 64);
        assert_eq!(fb.pixels.len(), 64 * 64 * 4);
        // oberer linker Pixel ist Gradient-Anfang, nicht Hintergrund.
        assert_eq!(fb.pixels[3], 0xff);
        // Balkenbereich liegt unten: Pixel im ersten Block sollte rot-lastig sein.
        let bar_h = (64 / 5).max(2);
        let y0 = 64 - bar_h * 2;
        let total_w = 64 - (64 / 6);
        let start_x = (64 - total_w) / 2;
        let off = (((y0 + 1) * 64 + (start_x + 1)) as usize) * 4;
        assert!(fb.pixels[off] > 200); // rot
        assert!(fb.pixels[off + 1] < 120);
    }

    #[test]
    fn from_scanout_validiert_pitch_und_groesse() {
        use crate::Scanout;
        use bruh_core::GuestPhys;
        let scanout = Scanout::rgba8(GuestPhys::new(0x4000), 2, 2);
        assert!(Framebuffer::from_scanout(scanout, vec![0; 16]).is_ok());
        assert!(Framebuffer::from_scanout(scanout, vec![0; 15]).is_err());
        let bad_pitch = Scanout {
            pitch_bytes: 4,
            ..scanout
        }; // kleiner als row_bytes
        assert!(Framebuffer::from_scanout(bad_pitch, vec![0; 8]).is_err());
    }

    #[test]
    fn from_scanout_kopiert_pitch_aware_rows() {
        use crate::Scanout;
        use bruh_core::GuestPhys;
        // width=2 (8 bytes/row), pitch=12 (4 bytes padding pro Zeile), height=2
        let scanout = Scanout {
            gpa: GuestPhys::new(0x4000),
            width: 2,
            height: 2,
            pitch_bytes: 12,
        };
        let mut bytes = vec![0u8; 24];
        // row 0: zwei Pixel
        bytes[0..4].copy_from_slice(&[1, 2, 3, 255]);
        bytes[4..8].copy_from_slice(&[4, 5, 6, 255]);
        // padding
        bytes[8..12].copy_from_slice(&[0xaa, 0xaa, 0xaa, 0xaa]);
        // row 1
        bytes[12..16].copy_from_slice(&[7, 8, 9, 255]);
        bytes[16..20].copy_from_slice(&[10, 11, 12, 255]);
        let fb = Framebuffer::from_scanout(scanout, bytes).unwrap();
        assert_eq!(fb.pixels.len(), 16);
        assert_eq!(&fb.pixels[0..8], &[1, 2, 3, 255, 4, 5, 6, 255]);
        assert_eq!(&fb.pixels[8..16], &[7, 8, 9, 255, 10, 11, 12, 255]);
    }
}
