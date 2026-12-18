//! Einfaches JSONL-Trace-Format für reproduzierbare CPU-Läufe.

use crate::{Backend, CpuSnapshot, ExitReason, Result};

/// Ein einzelner Trace-Eintrag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceEvent {
    pub step: u64,
    pub reason: ExitReason,
    pub snapshot: Option<CpuSnapshot>,
}

impl TraceEvent {
    pub fn to_json_line(&self) -> String {
        let reason = match self.reason {
            ExitReason::Halted => "\"halted\"".to_string(),
            ExitReason::Mmio { addr, write, value, size, instruction_len } => {
                format!("{{\"type\":\"mmio\",\"addr\":{addr},\"write\":{write},\"value\":{value},\"size\":{size},\"ilen\":{instruction_len}}}")
            }
            ExitReason::IoPort { port, write, size, value, instruction_len } => {
                format!("{{\"type\":\"io_port\",\"port\":{port},\"write\":{write},\"size\":{size},\"value\":{value},\"ilen\":{instruction_len}}}")
            }
            ExitReason::Hypercall { id, instruction_len } => {
                format!("{{\"type\":\"hypercall\",\"id\":{id},\"ilen\":{instruction_len}}}")
            }
            ExitReason::BudgetExhausted => "\"budget_exhausted\"".to_string(),
            ExitReason::Unknown(code) => format!("{{\"type\":\"unknown\",\"code\":{code}}}"),
        };
        let regs = match &self.snapshot {
            Some(s) => format!(
                ",\"regs\":{{\"rip\":{},\"rsp\":{},\"rax\":{},\"rflags\":{},\"cr0\":{},\"cr3\":{},\"cr4\":{},\"efer\":{}}}",
                s.rip, s.rsp, s.rax, s.rflags, s.cr0, s.cr3, s.cr4, s.efer
            ),
            None => String::new(),
        };
        format!("{{\"step\":{},\"reason\":{}{} }}", self.step, reason, regs)
    }
}

/// Schreibt Events als JSONL.
pub fn to_jsonl(events: &[TraceEvent]) -> String {
    let mut out = String::new();
    for event in events {
        out.push_str(&event.to_json_line());
        out.push('\n');
    }
    out
}

/// Führt Schritte aus und zeichnet jeden Exit auf (ohne Register-Snapshot).
pub fn run_traced<B: Backend>(backend: &mut B, budget: u64) -> Result<Vec<TraceEvent>> {
    let mut events = Vec::new();
    for step in 0..budget {
        let reason = backend.step()?;
        let done = matches!(
            reason,
            ExitReason::Halted | ExitReason::BudgetExhausted | ExitReason::Unknown(_)
        );
        events.push(TraceEvent {
            step,
            reason,
            snapshot: None,
        });
        if done {
            return Ok(events);
        }
    }
    events.push(TraceEvent {
        step: budget,
        reason: ExitReason::BudgetExhausted,
        snapshot: None,
    });
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonl_enthaelt_reason_und_regs() {
        let event = TraceEvent {
            step: 7,
            reason: ExitReason::Mmio {
                addr: 0x10000,
                write: true,
                value: 0xDEAD_BEEF,
                size: 4,
                instruction_len: 6,
            },
            snapshot: Some(CpuSnapshot {
                rip: 0x7005,
                rsp: 0x8000,
                rax: 0x10000,
                rflags: 2,
                cr0: 0x31,
                cr3: 0,
                cr4: 0,
                efer: 0,
            }),
        };
        let line = event.to_json_line();
        assert!(line.contains("\"step\":7"));
        assert!(line.contains("\"type\":\"mmio\""));
        assert!(line.contains("\"addr\":65536"));
        assert!(line.contains("\"rip\":28677"));
    }

    #[test]
    fn jsonl_mehrere_zeilen() {
        let events = vec![
            TraceEvent {
                step: 0,
                reason: ExitReason::IoPort {
                    port: 0x42,
                    write: true,
                    size: 1,
                    value: 0x7f,
                    instruction_len: 2,
                },
                snapshot: None,
            },
            TraceEvent {
                step: 1,
                reason: ExitReason::Halted,
                snapshot: None,
            },
        ];
        let out = to_jsonl(&events);
        let lines: Vec<_> = out.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("\"port\":66"));
        assert!(lines[1].contains("\"halted\""));
    }

    #[test]
    fn traced_run_haelt_bei_halt() {
        use crate::NullBackend;
        let mut cpu = NullBackend::new(0);
        let events = run_traced(&mut cpu, 10).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].reason, ExitReason::Halted);
    }
}
