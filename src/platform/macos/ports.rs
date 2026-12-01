use crate::application::{NetworkFamily, PortDiagnostic, PortInspector, PortOccupant};
use std::io;
use std::process::Command;

#[derive(Debug)]
pub struct MacPortInspector;

impl PortInspector for MacPortInspector {
    type Error = io::Error;
    fn inspect_tcp_port(&self, port: u16) -> io::Result<PortDiagnostic> {
        // netstat reads the kernel TCP table. Columns differ between macOS
        // releases (pid vs process:pid), so derive indices from the header.
        let output = Command::new("/usr/sbin/netstat")
            .env("LC_ALL", "C")
            .args(["-anv", "-p", "tcp"])
            .output()?;
        if !output.status.success() || !output.stderr.is_empty() {
            return Err(io::Error::other(format!(
                "TCP table query failed: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        parse_listeners(port, &String::from_utf8_lossy(&output.stdout))
    }
}

fn parse_listeners(port: u16, table: &str) -> io::Result<PortDiagnostic> {
    let mut rows = table.lines();
    let mut occupants = Vec::new();
    let Some(header) = rows.find(|line| line.starts_with("Proto ")) else {
        // netstat prints nothing when there are no internet sockets.
        if table.trim().is_empty() {
            return Ok(PortDiagnostic::new(port, occupants));
        }
        return Err(io::Error::other("missing TCP table header"));
    };
    let header = header
        .replace("Local Address", "local")
        .replace("Foreign Address", "foreign");
    let columns: Vec<_> = header.split_whitespace().collect();
    let owner = columns
        .iter()
        .position(|col| matches!(*col, "pid" | "process:pid"))
        .ok_or_else(|| io::Error::other("TCP table has no PID column"))?;
    for row in rows {
        let fields: Vec<_> = row.split_whitespace().collect();
        if fields.get(5) != Some(&"LISTEN") {
            continue;
        }
        if fields[3]
            .rsplit('.')
            .next()
            .and_then(|p| p.parse::<u16>().ok())
            != Some(port)
        {
            continue;
        }
        // Count from the right to allow spaces in the process name.
        let pid = fields
            .len()
            .checked_sub(columns.len() - owner)
            .and_then(|i| fields.get(i))
            .and_then(|field| field.rsplit(':').next())
            .and_then(|pid| pid.parse::<u32>().ok())
            .filter(|p| *p != 0)
            .ok_or_else(|| io::Error::other("listener has no observable PID"))?;
        if fields[0].contains('4') {
            occupants.push(PortOccupant::new(pid, NetworkFamily::V4));
        }
        if fields[0].contains('6') {
            occupants.push(PortOccupant::new(pid, NetworkFamily::V6));
        }
    }
    occupants.sort_unstable();
    occupants.dedup();
    Ok(PortDiagnostic::new(port, occupants))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    #[test]
    fn identifies_native_listeners_and_released_ports() {
        for (host, family) in [("127.0.0.1", NetworkFamily::V4), ("::1", NetworkFamily::V6)] {
            let listener = TcpListener::bind((host, 0)).unwrap();
            let port = listener.local_addr().unwrap().port();
            let diagnostic = MacPortInspector.inspect_tcp_port(port).unwrap();
            assert!(
                diagnostic
                    .occupants()
                    .contains(&PortOccupant::new(std::process::id(), family)),
                "{diagnostic:?}"
            );
            drop(listener);
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            loop {
                let diagnostic = MacPortInspector.inspect_tcp_port(port).unwrap();
                if !diagnostic
                    .occupants()
                    .contains(&PortOccupant::new(std::process::id(), family))
                {
                    break;
                }
                assert!(
                    std::time::Instant::now() < deadline,
                    "released listener still present: {diagnostic:?}"
                );
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }
}
