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
            ExitReason::Mmio {
                addr,
                write,
                value,
                size,
                instruction_len,
            } => {
                format!(
                    "{{\"type\":\"mmio\",\"addr\":{addr},\"write\":{write},\"value\":{value},\"size\":{size},\"ilen\":{instruction_len}}}"
                )
            }
            ExitReason::IoPort {
                port,
                write,
                size,
                value,
                instruction_len,
            } => {
                format!(
                    "{{\"type\":\"io_port\",\"port\":{port},\"write\":{write},\"size\":{size},\"value\":{value},\"ilen\":{instruction_len}}}"
                )
            }
            ExitReason::Hypercall {
                id,
                instruction_len,
            } => {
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TraceSummary {
    pub total: usize,
    pub halted: usize,
    pub budget_exhausted: usize,
    pub mmio: usize,
    pub io_port: usize,
    pub hypercall: usize,
    pub unknown: usize,
    pub first_step: Option<u64>,
    pub last_step: Option<u64>,
    pub last_rip: Option<u64>,
}

fn extract_u64_after(haystack: &str, needle: &str) -> Option<u64> {
    let pos = haystack.find(needle)?;
    let rest = &haystack[pos + needle.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn extract_reason_type(line: &str) -> &'static str {
    if line.contains("\"reason\":\"halted\"") {
        "halted"
    } else if line.contains("\"reason\":\"budget_exhausted\"") {
        "budget_exhausted"
    } else if line.contains("\"type\":\"mmio\"") {
        "mmio"
    } else if line.contains("\"type\":\"io_port\"") {
        "io_port"
    } else if line.contains("\"type\":\"hypercall\"") {
        "hypercall"
    } else if line.contains("\"type\":\"unknown\"") {
        "unknown"
    } else {
        "other"
    }
}

/// Summiert JSONL-Trace-Inhalt (best-effort, ohne JSON-Dependency).
pub fn summarize_jsonl(input: &str) -> TraceSummary {
    let mut s = TraceSummary::default();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.starts_with('{') {
            continue;
        }
        s.total += 1;
        match extract_reason_type(line) {
            "halted" => s.halted += 1,
            "budget_exhausted" => s.budget_exhausted += 1,
            "mmio" => s.mmio += 1,
            "io_port" => s.io_port += 1,
            "hypercall" => s.hypercall += 1,
            "unknown" => s.unknown += 1,
            _ => {}
        }
        if let Some(step) = extract_u64_after(line, "\"step\":") {
            if s.first_step.is_none() {
                s.first_step = Some(step);
            }
            s.last_step = Some(step);
        }
        if let Some(rip) = extract_u64_after(line, "\"rip\":") {
            s.last_rip = Some(rip);
        }
    }
    s
}

/// Erzeugt einen einfachen selbstständigen HTML-Report für ein JSONL-Trace.
pub fn html_report_jsonl(input: &str, title: &str) -> String {
    let summary = summarize_jsonl(input);
    let mut rows = String::new();
    for (i, line) in input.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || !line.starts_with('{') {
            continue;
        }
        let reason = extract_reason_type(line);
        let step = extract_u64_after(line, "\"step\":")
            .map(|v| v.to_string())
            .unwrap_or_default();
        let rip = extract_u64_after(line, "\"rip\":")
            .map(|v| format!("0x{v:x}"))
            .unwrap_or_default();
        let escaped = html_escape(line);
        rows.push_str(&format!(
            "<tr data-reason=\"{reason}\"><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td><code>{}</code></td></tr>\n",
            i + 1, step, reason, rip, escaped
        ));
    }
    format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>{title}</title>
<style>
body{{font-family:system-ui,sans-serif;margin:16px;background:#111;color:#eee}}
table{{border-collapse:collapse;width:100%;font-size:13px}}
th,td{{border:1px solid #333;padding:6px;vertical-align:top}}
th{{background:#1d1d1d;position:sticky;top:0}}
code{{white-space:pre-wrap;word-break:break-word}}
.controls button{{margin-right:8px;margin-bottom:8px}}
.pill{{display:inline-block;padding:2px 8px;border:1px solid #444;margin-right:8px}}
</style>
</head>
<body>
<h1>{title}</h1>
<div>
  <span class="pill">total: {total}</span>
  <span class="pill">mmio: {mmio}</span>
  <span class="pill">io_port: {io}</span>
  <span class="pill">hypercall: {hc}</span>
  <span class="pill">halted: {halted}</span>
  <span class="pill">budget: {budget}</span>
  <span class="pill">unknown: {unknown}</span>
  <span class="pill">last_rip: {last_rip}</span>
</div>
<div class="controls">
  <p>Filter:</p>
  <button onclick="filterReason('all')">all</button>
  <button onclick="filterReason('mmio')">mmio</button>
  <button onclick="filterReason('io_port')">io_port</button>
  <button onclick="filterReason('hypercall')">hypercall</button>
  <button onclick="filterReason('halted')">halted</button>
  <button onclick="filterReason('unknown')">unknown</button>
</div>
<table>
<thead><tr><th>#</th><th>step</th><th>reason</th><th>rip</th><th>json</th></tr></thead>
<tbody>
{rows}
</tbody>
</table>
<script>
function filterReason(r) {{
  document.querySelectorAll('tbody tr').forEach(tr => {{
    tr.style.display = (r === 'all' || tr.dataset.reason === r) ? '' : 'none';
  }});
}}
</script>
</body>
</html>
"#,
        title = html_escape(title),
        total = summary.total,
        mmio = summary.mmio,
        io = summary.io_port,
        hc = summary.hypercall,
        halted = summary.halted,
        budget = summary.budget_exhausted,
        unknown = summary.unknown,
        last_rip = summary
            .last_rip
            .map(|v| format!("0x{v:x}"))
            .unwrap_or_else(|| "-".into()),
        rows = rows,
    )
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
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

    #[test]
    fn summarize_und_html_report() {
        let input = "{\"step\":0,\"reason\":{\"type\":\"io_port\",\"port\":233,\"write\":true,\"size\":1,\"value\":65,\"ilen\":2} ,\"regs\":{\"rip\":28672,\"rsp\":32768,\"rax\":65,\"rflags\":2,\"cr0\":49,\"cr3\":0,\"cr4\":0,\"efer\":0}}\n{\"step\":1,\"reason\":\"halted\" ,\"regs\":{\"rip\":28674,\"rsp\":32768,\"rax\":65,\"rflags\":2,\"cr0\":49,\"cr3\":0,\"cr4\":0,\"efer\":0}}\n";
        let s = summarize_jsonl(input);
        assert_eq!(s.total, 2);
        assert_eq!(s.io_port, 1);
        assert_eq!(s.halted, 1);
        assert_eq!(s.last_rip, Some(28674));
        let html = html_report_jsonl(input, "test");
        assert!(html.contains("<html"));
        assert!(html.contains("io_port"));
        assert!(html.contains("test"));
    }
}
