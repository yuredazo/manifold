use iced::Element;
use iced::widget::column;

use super::widgets::{self, Row};
use super::{Body, Message, icons};
use crate::hub::{Snapshot, WatchGroup};

fn status(group: &WatchGroup) -> String {
    match (group.online, group.latency) {
        (true, Some(latency)) => format!("Online · {latency} ms"),
        (true, None) => "Online".into(),
        (false, _) => "Offline".into(),
    }
}

fn group_view(group: &WatchGroup, first: bool) -> Element<'_, Message> {
    let mut section = column![widgets::section_with(&group.name, status(group), first)];
    if !group.online {
        return section.push(widgets::small_empty(icons::WIFI_OFF, "Its feeds show up when it is online.")).into();
    }
    if group.feeds.is_empty() {
        return section.push(widgets::small_empty(icons::MONITOR, "Nothing shared yet.")).into();
    }
    for feed in &group.feeds {
        let toggle = if feed.watching {
            Message::StopWatching(group.device_key.clone(), feed.name.clone())
        } else {
            Message::Watch(group.device_key.clone(), feed.name.clone())
        };
        let glyph = if feed.sound_only { icons::VOLUME } else { icons::SMARTPHONE };
        section = section.push(
            Row::new(glyph, feed.label.as_str(), feed.detail.as_str())
                .lit(feed.watching)
                .trailing(widgets::round_button(if feed.watching { icons::SQUARE } else { icons::PLAY }, toggle.clone()))
                .on_press(toggle)
                .view(),
        );
    }
    section.into()
}

pub fn view(snapshot: &Snapshot) -> Body<'_> {
    if snapshot.devices.is_empty() {
        let action = widgets::quiet_button(None, "Pair a device", Message::PairFromWatch);
        return Body::centered(widgets::empty(icons::MONITOR_SMARTPHONE, "No paired devices", "Pair one to watch what it shares.", Some(action)));
    }
    if snapshot.watch.is_empty() {
        let action = widgets::quiet_button(None, "Open Devices", Message::Page(2));
        return Body::centered(widgets::empty(icons::PLAY, "Nothing to watch", "Turn on Show its feeds here for a device.", Some(action)));
    }
    let groups = snapshot.watch.iter().enumerate().map(|(index, group)| group_view(group, index == 0));
    Body::list(column(groups).into())
}
