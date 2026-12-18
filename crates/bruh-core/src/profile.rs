//! Hardware-Profile als Arbeitshypothesen. Quellen/Verifikation: docs/research.md.

/// Konkrete Konsolenrevision, die emuliert werden soll.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleProfile {
    XboxOne,
    XboxOneS,
    XboxOneX,
    SeriesS,
    SeriesX,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CpuProfile {
    pub family: &'static str,
    pub cores: u8,
    pub mhz: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuProfile {
    pub architecture: &'static str,
    pub compute_units: u16,
    pub tflops: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryProfile {
    pub megabytes: u32,
    pub bandwidth_mb_s: u32,
    pub scratchpad: &'static str,
}

impl ConsoleProfile {
    pub const ALL: &'static [Self] = &[
        Self::XboxOne,
        Self::XboxOneS,
        Self::XboxOneX,
        Self::SeriesS,
        Self::SeriesX,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::XboxOne => "Xbox One",
            Self::XboxOneS => "Xbox One S",
            Self::XboxOneX => "Xbox One X",
            Self::SeriesS => "Series S",
            Self::SeriesX => "Series X",
        }
    }

    pub const fn cpu(self) -> CpuProfile {
        match self {
            Self::XboxOne | Self::XboxOneS => CpuProfile {
                family: "Jaguar",
                cores: 8,
                mhz: 1750,
            },
            Self::XboxOneX => CpuProfile {
                family: "Jaguar",
                cores: 8,
                mhz: 2300,
            },
            Self::SeriesS => CpuProfile {
                family: "Zen 2",
                cores: 8,
                mhz: 3600,
            },
            Self::SeriesX => CpuProfile {
                family: "Zen 2",
                cores: 8,
                mhz: 3800,
            },
        }
    }

    pub const fn gpu(self) -> GpuProfile {
        match self {
            Self::XboxOne | Self::XboxOneS => GpuProfile {
                architecture: "GCN2",
                compute_units: 12,
                tflops: 1,
            },
            Self::XboxOneX => GpuProfile {
                architecture: "GCN5",
                compute_units: 40,
                tflops: 6,
            },
            Self::SeriesS => GpuProfile {
                architecture: "RDNA2",
                compute_units: 20,
                tflops: 4,
            },
            Self::SeriesX => GpuProfile {
                architecture: "RDNA2",
                compute_units: 52,
                tflops: 12,
            },
        }
    }

    pub const fn memory(self) -> MemoryProfile {
        match self {
            Self::XboxOne | Self::XboxOneS => MemoryProfile {
                megabytes: 8192,
                bandwidth_mb_s: 68_000,
                scratchpad: "32 MB ESRAM",
            },
            Self::XboxOneX => MemoryProfile {
                megabytes: 12_288,
                bandwidth_mb_s: 326_000,
                scratchpad: "32 MB ESRAM",
            },
            Self::SeriesS => MemoryProfile {
                megabytes: 8192,
                bandwidth_mb_s: 224_000,
                scratchpad: "16 MB Flash",
            },
            Self::SeriesX => MemoryProfile {
                megabytes: 16_384,
                bandwidth_mb_s: 448_000,
                scratchpad: "16 MB Flash",
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alle_profile_sind_vorhanden() {
        assert_eq!(ConsoleProfile::ALL.len(), 5);
        for p in ConsoleProfile::ALL {
            assert!(!p.name().is_empty());
            assert_eq!(p.cpu().cores, 8);
        }
    }

    #[test]
    fn serien_unterscheidet_sich() {
        assert_eq!(ConsoleProfile::SeriesX.gpu().compute_units, 52);
        assert_eq!(ConsoleProfile::SeriesS.gpu().compute_units, 20);
        assert_eq!(ConsoleProfile::SeriesX.memory().megabytes, 16_384);
    }
}
