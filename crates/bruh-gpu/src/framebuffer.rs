//! Linearer Software-Framebuffer (Phase-1-Helfer für erste sichtbare Ausgabe).

use std::fs;
use std::io;
use std::path::Path;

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
                format!("RGBA-Puffer hat {} Bytes, erwartet {expected}", pixels.len()),
            ));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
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
}
