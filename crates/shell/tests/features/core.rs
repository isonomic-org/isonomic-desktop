// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! The engine link and the services: start, status, the Home tab's data,
//! logs and Retry, a crashed engine started again with nothing lost, an
//! engine that cannot start, and Quit.

use std::time::{Duration, Instant};

use engine_link::{EngineLink, LinkConfig};
use isonomic_client::ClientError;
use isonomic_proto::{ErrorCode, ServiceState};

use crate::rig::{can_see_processes, settle, within, Rig, Tally, CALL, START};

#[test]
fn engine_link_status_logs_and_quit() {
    let Some(mut rig) = Rig::start("core") else {
        return;
    };
    let mut t = Tally::new("core");
    let started = Instant::now();
    let took = rig.wait("the engine to answer", START, |live| live.connected);
    t.check(
        "the link starts the engine and connects",
        true,
        format!("{took:?}"),
    );
    let live = rig.client().live().borrow().clone();
    t.check("welcome names the engine", live.engine.is_some(), "");
    t.check(
        "welcome names the session schema",
        live.schema.is_some(),
        "",
    );

    rig.healthy();
    t.check(
        "every core service healthy",
        true,
        format!("{:?} from start", started.elapsed()),
    );
    let client = rig.client();
    let status = rig
        .block_on(within(CALL, "system.status", client.status()))
        .unwrap();
    let names: Vec<&str> = status.services.iter().map(|s| s.name.as_str()).collect();
    t.check(
        "status lists the services, aggregate healthy",
        !names.is_empty() && status.aggregate == ServiceState::Healthy,
        names.join(", "),
    );
    t.check(
        "status gives a cold start time",
        status.cold_start_ms.is_some(),
        format!("{:?} ms", status.cold_start_ms),
    );
    t.check(
        "no problem reported while healthy",
        rig.link().problems().borrow().is_none(),
        "",
    );
    let profile = rig
        .block_on(within(CALL, "system.profile", client.profile()))
        .unwrap();
    t.check(
        "the hardware profile",
        profile.total_memory_bytes > 0 && !profile.profile.is_empty(),
        format!(
            "{} with {} GB",
            profile.profile,
            profile.total_memory_bytes >> 30
        ),
    );

    // The Home tab opens a service's logs, and offers Retry.
    for service in &status.services {
        let lines = rig.block_on(within(
            CALL,
            "system.logs",
            client.logs(&service.name, Some(50)),
        ));
        t.check(
            &format!("logs of {}", service.name),
            lines.is_ok(),
            match &lines {
                Ok(lines) => format!("{} lines", lines.len()),
                Err(e) => e.to_string(),
            },
        );
    }
    if let Some(first) = status.services.first() {
        let retried = rig.block_on(within(CALL, "system.retry", client.retry(&first.name)));
        // A healthy service is not retried, but the call is served.
        let served = match &retried {
            Ok(()) => true,
            Err(ClientError::Engine(e)) => e.code == ErrorCode::NotDegraded,
            Err(_) => false,
        };
        t.check(
            "Retry from the logs view",
            served,
            format!("{} {retried:?}", first.name),
        );
        let unknown = rig.block_on(within(
            CALL,
            "system.logs",
            client.logs("no-such-service", None),
        ));
        t.check(
            "logs of a service that does not exist are refused",
            unknown.is_err(),
            "",
        );
    }

    // A crashed engine: the link starts it again, nothing is lost.
    let id = rig
        .block_on(within(CALL, "identity.get", client.identity()))
        .unwrap()
        .id;
    if can_see_processes() {
        match rig.engine_pid() {
            Some(pid) => {
                let _ = std::process::Command::new("kill")
                    .args(["-9", &pid.to_string()])
                    .status();
                rig.wait("the link to see the engine gone", START, |live| {
                    !live.connected
                });
                let back = Instant::now();
                rig.healthy();
                t.check(
                    "a killed engine is started again and healthy",
                    true,
                    format!("{:?}", back.elapsed()),
                );
                let again = rig
                    .block_on(within(CALL, "identity.get", client.identity()))
                    .unwrap();
                t.check(
                    "the same ID after the crash",
                    again.id == id && !again.created,
                    "",
                );
            }
            None => {
                t.check(
                    "the engine's process is found",
                    false,
                    "no process for this Capsule",
                );
            }
        }
    } else {
        t.skip(
            "a killed engine is started again",
            "this system's process table is not readable",
        );
    }

    // A second link to the same Capsule finds the running engine.
    let config = LinkConfig::from_environment().unwrap();
    let second = EngineLink::start(config, None).unwrap();
    let mut live = second.client().live();
    let joined =
        rig.block_on(async { tokio::time::timeout(CALL, live.wait_for(|l| l.connected)).await });
    t.check(
        "a second launch connects to the running engine",
        joined.is_ok(),
        "",
    );
    drop(second);

    let left = rig.quit();
    t.check(
        "Quit stops the engine and every service",
        left.is_empty() || !can_see_processes(),
        format!("left running: {left:?}"),
    );
    t.finish();
}

#[test]
fn an_engine_that_cannot_start_says_why() {
    let Some(rig) = Rig::start("core") else {
        return;
    };
    let mut t = Tally::new("core");
    // The rig's own engine answers first: a link that has not connected yet
    // starts its engine again later, with whatever environment is current.
    rig.healthy();
    // A second link, to its own Capsule, with no engine where it looks.
    let missing = rig.capsule.parent().unwrap().join("no-engine-here");
    let capsule = rig.sibling("Unstartable");
    std::env::set_var("ISONOMIC_CAPSULE_DIR", &capsule);
    std::env::set_var(engine_link::ENV_ENGINE_BIN, &missing);
    let config = LinkConfig::from_environment().unwrap();
    let link = EngineLink::start(config, None).unwrap();
    let mut problems = link.problems();
    let said = rig.block_on(async {
        tokio::time::timeout(Duration::from_secs(20), problems.wait_for(|p| p.is_some())).await
    });
    let text = said
        .ok()
        .and_then(|p| p.ok().map(|p| p.clone().unwrap_or_default()))
        .unwrap_or_default();
    t.check(
        "a missing engine is reported in plain words",
        !text.is_empty(),
        text.lines().next().unwrap_or(""),
    );
    t.check(
        "the window stays disconnected, not hung",
        !link.client().live().borrow().connected,
        "",
    );
    drop(link);
    // The rig's own engine must still answer.
    std::env::set_var("ISONOMIC_CAPSULE_DIR", &rig.capsule);
    std::env::set_var(engine_link::ENV_ENGINE_BIN, &rig.engine);
    let ok = settle(|| rig.client().live().borrow().connected, START);
    t.check("the first engine is unaffected", ok, "");
    t.finish();
}
