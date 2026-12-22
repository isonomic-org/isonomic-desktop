// Copyright 2026 Anud Inc.
// SPDX-License-Identifier: GPL-3.0-or-later

//! A service's last lines, in a dialog: the log view Home uses, which
//! follows the service and offers Retry while it is degraded.

use std::sync::Arc;

use isonomic_client::Live;
use tokio::sync::watch;
use ui::component::button::Button;
use ui::component::dialog::DialogFooter;
use ui::component::WindowExt as _;
use ui::{tokens, App, AppContext as _, ParentElement as _, SharedString, Window};

use super::super::ids;
use crate::logs::{LogSource, LogsView};

/// Open the log of `service`, named `name` for the person.
pub fn open(
    service: String,
    name: SharedString,
    source: Arc<dyn LogSource>,
    live: watch::Receiver<Live>,
    window: &mut Window,
    cx: &mut App,
) {
    let view = cx.new(|cx| LogsView::new(service, source, live, cx));
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(SharedString::from(format!("{name} log")))
            .centered()
            .w(tokens::content_width())
            .child(view.clone())
            .footer(
                DialogFooter::new().child(
                    Button::new(ids::part(&ids::control("engine", "log-dialog"), "done"))
                        .label("Done")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            )
    });
}
