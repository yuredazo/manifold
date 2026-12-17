use iced::widget::column;

use super::widgets::{self, Row};
use super::reorder::{self, Entry};
use super::{Body, Message, icons, motion, theme};
use crate::capture::ShareKind;
use crate::hub::Snapshot;

const VIGEM_RELEASES: &str = "https://github.com/nefarius/ViGEmBus/releases/latest";
const SHARE_LABEL: &str = "Share a window, display or camera";
const PAUSED: &str = "Paused, devices see nothing";

pub fn glyph(kind: ShareKind) -> &'static [u8] {
    match kind {
        ShareKind::Window => icons::APP_WINDOW,
        ShareKind::Display => icons::MONITOR,
        ShareKind::Camera => icons::CAMERA,
        ShareKind::Spout | ShareKind::Lantern => icons::LAYERS,
    }
}

pub fn view(snapshot: &Snapshot) -> Body<'_> {
    let mut page = column![];
    let mut notices = 0;
    if let Some(problem) = &snapshot.problem {
        page = page.push(widgets::notice(icons::CIRCLE_ALERT, problem.clone(), Some(("Dismiss", Message::DismissProblem))));
        notices += 1;
    }
    if snapshot.pads_need_driver {
        let words = "A controller on another device can't reach this PC until the ViGEmBus driver is installed.".to_string();
        page = page.push(widgets::notice(icons::GAMEPAD, words, Some(("Download", Message::OpenUrl(VIGEM_RELEASES)))));
        notices += 1;
    }
    for controller in &snapshot.controllers {
        let words = format!("{} can control {}", controller.name, controller.share);
        page = page.push(widgets::notice(icons::POINTER, words, Some(("Stop", Message::StopControl(controller.key.clone())))));
        notices += 1;
    }
    let (pause_glyph, pause) = if snapshot.paused { (icons::PLAY, Message::Pause(false)) } else { (icons::PAUSE, Message::Pause(true)) };
    if snapshot.shares.is_empty() {
        let action = widgets::quiet_button(Some(icons::PLUS), SHARE_LABEL, Message::OpenPicker);
        let line = if snapshot.paused { PAUSED } else { "It is captured only while a device watches." };
        let empty = widgets::empty(icons::MONITOR, "Nothing shared", line, Some(action));
        let body = if notices == 0 { Body::centered(empty) } else { Body::list(page.push(empty).into()) };
        return body.action(widgets::icon_button(pause_glyph, pause));
    }
    let meta = if snapshot.paused { PAUSED.to_string() } else { String::new() };
    page = page.push(widgets::section_with("Shared", meta, notices == 0));
    if snapshot.can_watch == 0 {
        let words = "No paired device may watch yet. Choose what each one can watch in Devices.".to_string();
        page = page.push(widgets::notice(icons::SHIELD_ALERT, words, None));
    }
    let mut rows = Vec::new();
    for share in &snapshot.shares {
        let eye = if share.watched_here || share.can_watch_here {
            widgets::toggle_button(icons::EYE, share.watched_here, Message::WatchHere(share.feed.clone(), !share.watched_here))
        } else {
            widgets::disabled_button(icons::EYE)
        };
        let row = Row::new(glyph(share.kind), share.label.as_str(), share.detail.as_str())
            .lit(share.watching > 0)
            .dim(snapshot.paused)
            .trailing(eye)
            .trailing(widgets::icon_button(icons::X, Message::Unshare(share.feed.clone())));
        rows.push(Entry { key: share.feed.clone(), row: motion::hover_surface(row.view(), theme::ROW, theme::ROW_HOVER) });
    }
    page = page.push(reorder::list(rows, Message::MoveShare));
    Body::list(page.into()).action(widgets::icon_button(pause_glyph, pause)).pill(widgets::filled_pill(icons::PLUS, SHARE_LABEL, Message::OpenPicker))
}
