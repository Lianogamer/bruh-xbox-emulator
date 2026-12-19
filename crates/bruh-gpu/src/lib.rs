//! GPU-Grundlagen. PM4-Format und POC-Semantik sind getrennt.
//! PM4-Hardware-Opcode-Semantik kommt erst nach verifizierten Quellen.

pub mod dxbc;
pub mod framebuffer;
pub mod pm4;

use bruh_core::{Error, Result};

pub use bruh_core::GuestPhys;
pub use pm4::{
    PacketType, PacketView, RenderOp, Type3Packet, decode_packet, iter_type3_packets,
    parse_type3_header,
};

/// Beschreibt einen linearen RGBA8-Scanout im Gast-Speicher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scanout {
    pub gpa: GuestPhys,
    pub width: u32,
    pub height: u32,
    pub pitch_bytes: u32,
}
impl Scanout {
    pub fn rgba8(gpa: GuestPhys, width: u32, height: u32) -> Self {
        Self {
            gpa,
            width,
            height,
            pitch_bytes: width.saturating_mul(4),
        }
    }
    pub fn byte_len(&self) -> usize {
        (self.pitch_bytes as usize) * (self.height as usize)
    }
}

/// Beschreibt eine lineare RGBA8-Surface im Gast-Speicher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surface {
    pub gpa: GuestPhys,
    pub width: u32,
    pub height: u32,
    pub pitch_bytes: u32,
}
impl Surface {
    pub fn rgba8(gpa: GuestPhys, width: u32, height: u32) -> Self {
        Self {
            gpa,
            width,
            height,
            pitch_bytes: width.saturating_mul(4),
        }
    }
    pub fn len(&self) -> usize {
        (self.pitch_bytes as usize) * (self.height as usize)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn validate(&self) -> Result<()> {
        let row = (self.width as usize)
            .checked_mul(4)
            .ok_or(Error::OutOfBounds {
                addr: self.gpa.0,
                len: self.width as u64,
            })?;
        if (self.pitch_bytes as usize) < row {
            return Err(Error::OutOfBounds {
                addr: self.gpa.0,
                len: self.pitch_bytes as u64,
            });
        }
        Ok(())
    }
}

/// Einfacher Ringbuffer (GPA-basiert, POC).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RingBuffer {
    pub base: GuestPhys,
    pub size_dwords: u32,
    pub read_ptr: u32,
    pub write_ptr: u32,
}
impl RingBuffer {
    pub fn new(base: GuestPhys, size_dwords: u32) -> Self {
        Self {
            base,
            size_dwords,
            read_ptr: 0,
            write_ptr: 0,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.read_ptr == self.write_ptr
    }
    pub fn available_dwords(&self) -> u32 {
        if self.write_ptr >= self.read_ptr {
            self.write_ptr - self.read_ptr
        } else {
            self.size_dwords - self.read_ptr + self.write_ptr
        }
    }
}

/// Minimale interne Shader-IR (POC, kein DXBC/ISA).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShaderIr {
    Solid { rgba: [u8; 4] },
    Textured { texture_index: usize },
}

/// POC-GPU-Kommandos (eigene Test-Opcode-IDs, NICHT echte PM4-Hardware-IDs).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuCommand {
    Nop,
    Clear {
        rgba: [u8; 4],
    },
    DrawRect {
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        rgba: [u8; 4],
    },
    DrawRectShader {
        x: u32,
        y: u32,
        w: u32,
        h: u32,
        shader_index: u32,
    },
    Present,
    Fence {
        value: u32,
    },
}
pub const POC_OP_NOP: u8 = 0x00;
pub const POC_OP_CLEAR: u8 = 0x10;
pub const POC_OP_DRAW_RECT: u8 = 0x11;
pub const POC_OP_DRAW_RECT_SHADER: u8 = 0x12;
pub const POC_OP_PRESENT: u8 = 0x20;
pub const POC_OP_FENCE: u8 = 0x30;

#[derive(Debug, Clone, Copy)]
struct PocOpcodeDesc {
    opcode: u8,
    name: &'static str,
    min_dwords: usize,
}

const POC_OPCODE_TABLE: &[PocOpcodeDesc] = &[
    PocOpcodeDesc {
        opcode: POC_OP_NOP,
        name: "NOP",
        min_dwords: 0,
    },
    PocOpcodeDesc {
        opcode: POC_OP_CLEAR,
        name: "CLEAR",
        min_dwords: 1,
    },
    PocOpcodeDesc {
        opcode: POC_OP_DRAW_RECT,
        name: "DRAW_RECT",
        min_dwords: 5,
    },
    PocOpcodeDesc {
        opcode: POC_OP_DRAW_RECT_SHADER,
        name: "DRAW_RECT_SHADER",
        min_dwords: 5,
    },
    PocOpcodeDesc {
        opcode: POC_OP_PRESENT,
        name: "PRESENT",
        min_dwords: 0,
    },
    PocOpcodeDesc {
        opcode: POC_OP_FENCE,
        name: "FENCE",
        min_dwords: 1,
    },
];

pub fn poc_opcode_name(opcode: u8) -> Option<&'static str> {
    POC_OPCODE_TABLE
        .iter()
        .find(|d| d.opcode == opcode)
        .map(|d| d.name)
}

/// Deterministische Phase-3-Demo (POC): Toy-IL -> ShaderIr + Textur + DrawRectShader.
/// Kein echtes DXBC, keine echte Xbox-GPU-ISA.
pub fn render_homebrew_gpu_demo() -> framebuffer::Framebuffer {
    fn t3(opcode: u8, count: u16) -> u32 {
        (1u32 << 30) | ((count as u32) << 16) | ((opcode as u32) << 8)
    }
    let mut gpu = SoftwareGpu::new(320, 180);
    let tex = framebuffer::Texture::checker(
        16,
        16,
        [0xff, 0x4d, 0x4d, 0xff],
        [0x4d, 0xa6, 0xff, 0xff],
        4,
    );
    let tex_idx = gpu.push_texture(tex);
    let solid = gpu.push_shader(
        dxbc::translate_toy_il(&[0xB1, 0x20, 0x60, 0x20, 0xff]).expect("toy il solid"),
    );
    let textured =
        gpu.push_shader(dxbc::translate_toy_il(&[0xB2, tex_idx as u8]).expect("toy il textured"));
    let cmds = [
        t3(POC_OP_CLEAR, 1),
        u32::from_le_bytes([0x10, 0x10, 0x18, 0xff]),
        t3(POC_OP_DRAW_RECT_SHADER, 5),
        20,
        20,
        120,
        80,
        solid as u32,
        t3(POC_OP_DRAW_RECT_SHADER, 5),
        170,
        40,
        96,
        96,
        textured as u32,
        t3(POC_OP_PRESENT, 0),
    ];
    let n = gpu
        .execute_buffer(&cmds)
        .expect("homebrew gpu demo commands");
    debug_assert_eq!(n, 4);
    debug_assert_eq!(gpu.present_count, 1);
    gpu.framebuffer
}

/// Semantik-Layer (POC): mappt geparstes PM4-Type3-Paket auf POC-GPU-Kommando.
pub fn decode_poc_command(header: u32, payload: &[u32]) -> Result<GpuCommand> {
    let Some(pkt) = parse_type3_header(header) else {
        return Err(Error::Unsupported("nur PM4 Type3 im POC-Decoder"));
    };
    let expected = pkt.count as usize; // POC: count = payload dwords
    if payload.len() != expected {
        return Err(Error::Parse("PM4 payload length mismatch"));
    }
    let Some(desc) = POC_OPCODE_TABLE.iter().find(|d| d.opcode == pkt.opcode) else {
        return Err(Error::Unsupported("unbekannter POC-GPU-Opcode"));
    };
    if payload.len() < desc.min_dwords {
        return Err(Error::Parse("POC opcode payload zu kurz"));
    }
    match pkt.opcode {
        POC_OP_NOP => Ok(GpuCommand::Nop),
        POC_OP_CLEAR => Ok(GpuCommand::Clear {
            rgba: payload[0].to_le_bytes(),
        }),
        POC_OP_DRAW_RECT => Ok(GpuCommand::DrawRect {
            x: payload[0],
            y: payload[1],
            w: payload[2],
            h: payload[3],
            rgba: payload[4].to_le_bytes(),
        }),
        POC_OP_DRAW_RECT_SHADER => Ok(GpuCommand::DrawRectShader {
            x: payload[0],
            y: payload[1],
            w: payload[2],
            h: payload[3],
            shader_index: payload[4],
        }),
        POC_OP_PRESENT => Ok(GpuCommand::Present),
        POC_OP_FENCE => Ok(GpuCommand::Fence { value: payload[0] }),
        _ => Err(Error::Unsupported("unbekannter POC-GPU-Opcode")),
    }
}

pub struct SoftwareGpu {
    pub framebuffer: framebuffer::Framebuffer,
    pub present_count: u64,
    pub completed_fence: u32,
    pub textures: Vec<framebuffer::Texture>,
    pub shaders: Vec<ShaderIr>,
}
impl SoftwareGpu {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            framebuffer: framebuffer::Framebuffer::new(width, height, [0, 0, 0, 255]),
            present_count: 0,
            completed_fence: 0,
            textures: Vec::new(),
            shaders: Vec::new(),
        }
    }

    pub fn push_texture(&mut self, tex: framebuffer::Texture) -> usize {
        let idx = self.textures.len();
        self.textures.push(tex);
        idx
    }

    pub fn push_shader(&mut self, shader: ShaderIr) -> usize {
        let idx = self.shaders.len();
        self.shaders.push(shader);
        idx
    }
    pub fn execute(&mut self, cmd: GpuCommand) {
        match cmd {
            GpuCommand::Nop => {}
            GpuCommand::Clear { rgba } => self.framebuffer.clear(rgba),
            GpuCommand::DrawRect { x, y, w, h, rgba } => {
                self.framebuffer.fill_rect(x, y, w, h, rgba)
            }
            GpuCommand::DrawRectShader {
                x,
                y,
                w,
                h,
                shader_index,
            } => {
                let Some(shader) = self.shaders.get(shader_index as usize).cloned() else {
                    return;
                };
                match shader {
                    ShaderIr::Solid { rgba } => self.framebuffer.fill_rect(x, y, w, h, rgba),
                    ShaderIr::Textured { texture_index } => {
                        if let Some(tex) = self.textures.get(texture_index).cloned() {
                            self.framebuffer.blit_textured(x, y, w, h, &tex);
                        }
                    }
                }
            }
            GpuCommand::Present => self.present_count += 1,
            GpuCommand::Fence { value } => self.completed_fence = value,
        }
    }
    pub fn execute_buffer(&mut self, dwords: &[u32]) -> Result<usize> {
        let mut executed = 0usize;
        for pkt in iter_type3_packets(dwords) {
            let pkt = pkt?;
            let cmd = decode_poc_command(pkt.header, pkt.payload)?;
            self.execute(cmd);
            executed += 1;
        }
        Ok(executed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba8_surface_len_ist_breite_mal_hoehe_mal_4() {
        let s = Surface::rgba8(GuestPhys::new(0x1000), 32, 32);
        assert_eq!(s.len(), 4096);
    }

    #[test]
    fn rgba8_surface_lehnt_ungueltiges_layout_ab() {
        let mut s = Surface::rgba8(GuestPhys::new(0x1000), 32, 32);
        s.pitch_bytes = 8;
        assert!(s.validate().is_err());
    }

    #[test]
    fn type3_header_aus_rohen_bits() {
        let header = (3u32 << 30) | (1u32 << 16) | (0x22u32 << 8);
        assert_eq!(PacketType::from_header(header), PacketType::Unknown(3));
    }

    #[test]
    fn packet_typ_wird_aus_header_gelesen() {
        let header = 1u32 << 30;
        assert_eq!(PacketType::from_header(header), PacketType::Packet);
    }

    #[test]
    fn decode_packet_ist_noch_nicht_implementiert() {
        let err = decode_packet(0, &[]).unwrap_err();
        assert_eq!(err, Error::Unsupported("PM4-Dekodierung kommt in Phase 3"));
    }

    #[test]
    fn scanout_rgba8_berechnet_pitch_und_laenge() {
        let s = Scanout::rgba8(GuestPhys::new(0x4000), 32, 32);
        assert_eq!(s.pitch_bytes, 128);
        assert_eq!(s.byte_len(), 4096);
    }

    #[test]
    fn poc_gpu_execute_buffer_clear_rect_present() {
        fn t3(opcode: u8, count: u16) -> u32 {
            (1u32 << 30) | ((count as u32) << 16) | ((opcode as u32) << 8)
        }
        let mut gpu = SoftwareGpu::new(16, 16);
        let rgba_green = u32::from_le_bytes([0, 255, 0, 255]);
        let rgba_red = u32::from_le_bytes([255, 0, 0, 255]);
        let buf = [
            t3(POC_OP_CLEAR, 1),
            rgba_green,
            t3(POC_OP_DRAW_RECT, 5),
            2,
            3,
            4,
            5,
            rgba_red,
            t3(POC_OP_PRESENT, 0),
        ];
        let n = gpu.execute_buffer(&buf).unwrap();
        assert_eq!(n, 3);
        assert_eq!(gpu.present_count, 1);
        let px = &gpu.framebuffer.pixels[((3 * 16 + 2) * 4)..((3 * 16 + 2) * 4 + 4)];
        assert_eq!(px, [255, 0, 0, 255]);
        let px2 = &gpu.framebuffer.pixels[0..4];
        assert_eq!(px2, [0, 255, 0, 255]);
    }

    #[test]
    fn pm4_iterator_parst_type3_stream() {
        fn t3(opcode: u8, count: u16) -> u32 {
            (1u32 << 30) | ((count as u32) << 16) | ((opcode as u32) << 8)
        }
        let buf = [t3(0x10, 1), 0x11223344, t3(0x20, 0)];
        let pkts: Vec<_> = iter_type3_packets(&buf).map(|r| r.unwrap()).collect();
        assert_eq!(pkts.len(), 2);
        assert_eq!(pkts[0].packet.opcode, 0x10);
        assert_eq!(pkts[0].payload, &[0x11223344]);
        assert_eq!(pkts[1].packet.opcode, 0x20);
        assert!(pkts[1].payload.is_empty());
    }

    #[test]
    fn pm4_truncated_payload_gibt_fehler() {
        fn t3(opcode: u8, count: u16) -> u32 {
            (1u32 << 30) | ((count as u32) << 16) | ((opcode as u32) << 8)
        }
        let buf = [t3(POC_OP_CLEAR, 1)]; // payload fehlt
        let err = SoftwareGpu::new(8, 8).execute_buffer(&buf).unwrap_err();
        assert_eq!(err, Error::Parse("PM4 payload truncated"));
    }

    #[test]
    fn fence_command_updates_completed_fence() {
        fn t3(opcode: u8, count: u16) -> u32 {
            (1u32 << 30) | ((count as u32) << 16) | ((opcode as u32) << 8)
        }
        let mut gpu = SoftwareGpu::new(8, 8);
        let buf = [
            t3(POC_OP_FENCE, 1),
            42u32,
            t3(POC_OP_PRESENT, 0),
            t3(POC_OP_FENCE, 1),
            99u32,
        ];
        let n = gpu.execute_buffer(&buf).unwrap();
        assert_eq!(n, 3);
        assert_eq!(gpu.present_count, 1);
        assert_eq!(gpu.completed_fence, 99);
    }

    #[test]
    fn golden_gpu_poc_frame_hash() {
        fn t3(opcode: u8, count: u16) -> u32 {
            (1u32 << 30) | ((count as u32) << 16) | ((opcode as u32) << 8)
        }
        let mut gpu = SoftwareGpu::new(64, 64);
        let green = u32::from_le_bytes([0x20, 0x60, 0x20, 0xff]);
        let white = u32::from_le_bytes([0xf0, 0xf0, 0xf0, 0xff]);
        let red = u32::from_le_bytes([0xd0, 0x30, 0x30, 0xff]);
        let blue = u32::from_le_bytes([0x30, 0x60, 0xd0, 0xff]);
        let frame1 = [
            t3(POC_OP_CLEAR, 1),
            green,
            t3(POC_OP_DRAW_RECT, 5),
            20,
            20,
            120,
            80,
            white,
            t3(POC_OP_DRAW_RECT, 5),
            60,
            50,
            40,
            30,
            red,
            t3(POC_OP_PRESENT, 0),
        ];
        let frame2 = [
            t3(POC_OP_DRAW_RECT, 5),
            10,
            10,
            30,
            30,
            blue,
            t3(POC_OP_PRESENT, 0),
        ];
        assert_eq!(gpu.execute_buffer(&frame1).unwrap(), 4);
        let h1 = gpu.framebuffer.fnv1a64();
        assert_eq!(gpu.execute_buffer(&frame2).unwrap(), 2);
        let h2 = gpu.framebuffer.fnv1a64();
        assert_eq!(gpu.present_count, 2);
        assert_ne!(h1, h2);
        // golden hashes (stable for this POC command sequence)
        assert_eq!(h1, 16331019242498563877u64);
        assert_eq!(h2, 17714739178551760421u64);
    }

    #[test]
    fn golden_textured_blit_frame_hash() {
        use crate::framebuffer::Texture;
        let tex = Texture::checker(8, 8, [0xff, 0x00, 0x00, 0xff], [0x00, 0x00, 0xff, 0xff], 2);
        let mut fb = crate::framebuffer::Framebuffer::new(32, 32, [0x10, 0x10, 0x10, 0xff]);
        fb.blit_textured(4, 4, 16, 16, &tex);
        fb.blit_textured(20, 20, 8, 8, &tex);
        let h = fb.fnv1a64();
        // Stabiler Golden-Hash (RGBA8 row-major, nearest sampling).
        assert_eq!(h, 0x7c56_f9d2_791a_09a5u64);
    }

    #[test]
    fn golden_shader_ir_textured_and_solid() {
        fn t3(opcode: u8, count: u16) -> u32 {
            (1u32 << 30) | ((count as u32) << 16) | ((opcode as u32) << 8)
        }
        let mut gpu = SoftwareGpu::new(32, 32);
        let tex_idx = gpu.push_texture(crate::framebuffer::Texture::checker(
            8,
            8,
            [0xff, 0x40, 0x20, 0xff],
            [0x20, 0x40, 0xff, 0xff],
            2,
        ));
        let solid = gpu.push_shader(ShaderIr::Solid {
            rgba: [0x00, 0xcc, 0x55, 0xff],
        });
        let textured = gpu.push_shader(ShaderIr::Textured {
            texture_index: tex_idx,
        });
        let buf = [
            t3(POC_OP_CLEAR, 1),
            0xff10_1010u32,
            t3(POC_OP_DRAW_RECT_SHADER, 5),
            2,
            2,
            10,
            10,
            solid as u32,
            t3(POC_OP_DRAW_RECT_SHADER, 5),
            14,
            10,
            16,
            16,
            textured as u32,
            t3(POC_OP_PRESENT, 0),
        ];
        assert_eq!(gpu.execute_buffer(&buf).unwrap(), 4);
        let h = gpu.framebuffer.fnv1a64();
        // Stabiler Golden-Hash (Solid + Textured Shader-IR, RGBA8).
        assert_eq!(h, 0x17d4_25bc_8b4b_d5c5u64);
    }

    #[test]
    fn golden_homebrew_gpu_demo_shader_texture() {
        let fb = render_homebrew_gpu_demo();
        let h = fb.fnv1a64();
        // Stabiler Golden-Hash (Toy-IL -> ShaderIr + Textur + DrawRectShader).
        assert_eq!(h, 0xc9f0_4d5b_695b_7a25u64);
    }
}
