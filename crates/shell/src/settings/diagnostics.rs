// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The diagnostics file: the versions, the engine's status and each
//! service's last lines, in plain text. Only what the SDK's client gives:
//! `system.subscribe` (through the client's watch) and `system.logs`.

use isonomic_client::Live;

use super::engine::SettingsEngine;
use super::pages::engine::{plain_name, state_word, window_version};

/// Ask for each service's last lines and put them with the status.
pub async fn gather(live: &Live, engine: &dyn SettingsEngine) -> String {
    let mut logs = Vec::new();
    if let Some(system) = &live.system {
        for service in &system.services {
            let lines = engine.last_lines(&service.name).await;
            logs.push((service.name.clone(), lines));
        }
    }
    compose(live, &logs)
}

/// The file's text from what was gathered.
pub fn compose(live: &Live, logs: &[(String, Result<Vec<String>, String>)]) -> String {
    let mut out = String::new();
    out.push_str("Isonomic diagnostics\n\n");
    out.push_str(&format!("Isonomic Desktop {}\n", window_version()));
    out.push_str(&format!(
        "Engine {}\n",
        live.engine.as_deref().unwrap_or("version unknown")
    ));
    out.push_str(&format!(
        "Engine reachable: {}\n",
        if live.connected { "yes" } else { "no" }
    ));
    match &live.system {
        None => out.push_str("\nNo status from the engine.\n"),
        Some(system) => {
            out.push_str("\nServices\n");
            for service in &system.services {
                let (word, _) = state_word(service.state);
                out.push_str(&format!(
                    "- {} ({}): {word}, restarted {} times\n",
                    plain_name(&service.name),
                    service.name,
                    service.restart_count
                ));
            }
            if let Some(ms) = system.cold_start_ms {
                out.push_str(&format!("Core services came up in {ms} ms\n"));
            }
        }
    }
    for (service, lines) in logs {
        out.push_str(&format!("\nLast lines of {service}\n"));
        match lines {
            Ok(lines) if lines.is_empty() => out.push_str("(none)\n"),
            Ok(lines) => {
                for line in lines {
                    out.push_str(line);
                    out.push('\n');
                }
            }
            Err(why) => out.push_str(&format!("(could not read: {why})\n")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use isonomic_proto::{ServiceState, ServiceStatus, SystemStatus};

    #[test]
    fn the_file_holds_versions_status_and_lines() {
        let live = Live {
            connected: true,
            engine: Some("1.2.3".into()),
            system: Some(SystemStatus {
                aggregate: ServiceState::Degraded,
                services: vec![ServiceStatus {
                    name: "postgres".into(),
                    tier: 0,
                    state: ServiceState::Degraded,
                    restart_count: 3,
                    last_healthy_unix: None,
                }],
                cold_start_ms: None,
            }),
            ..Live::default()
        };
        let text = compose(
            &live,
            &[("postgres".into(), Ok(vec!["could not bind".into()]))],
        );
        assert!(text.contains("Engine 1.2.3"));
        assert!(text.contains("- Database (postgres): Degraded, restarted 3 times"));
        assert!(text.contains("could not bind"));
        let failed = compose(&Live::default(), &[("valkey".into(), Err("gone".into()))]);
        assert!(failed.contains("Engine reachable: no"));
        assert!(failed.contains("(could not read: gone)"));
    }
}
