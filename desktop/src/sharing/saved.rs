use super::{SHARE_FRAME_RATES, SharedWindow, Sound};
use crate::capture::ShareKind;
use manifold_protocol::control::DEFAULT_FPS;
use serde_json::{Map, Value, json};

const MAX_SAVED_SHARES: usize = 32;
const MAX_SAVED_TEXT: usize = 512;

const KINDS: [(ShareKind, &str); 5] =
    [(ShareKind::Window, "window"), (ShareKind::Display, "display"), (ShareKind::Camera, "camera"), (ShareKind::Spout, "spout"), (ShareKind::Lantern, "lantern")];

fn kind_name(kind: ShareKind) -> &'static str {
    KINDS.iter().find(|(known, _)| *known == kind).map_or("window", |(_, name)| name)
}

pub(super) fn encode_shares(shares: &[SharedWindow]) -> String {
    let list: Vec<Value> = shares
        .iter()
        .map(|window| {
            let mut entry = Map::new();
            entry.insert("kind".into(), json!(kind_name(window.kind)));
            entry.insert("name".into(), json!(window.feed_name));
            entry.insert("title".into(), json!(window.title));
            entry.insert("process".into(), json!(window.process));
            entry.insert("class".into(), json!(window.window_class));
            match window.sound {
                Sound::Off => {}
                Sound::With => {
                    entry.insert("sound".into(), json!("with"));
                }
                Sound::Only => {
                    entry.insert("sound".into(), json!("only"));
                }
            }
            if window.kind == ShareKind::Camera {
                entry.insert("device".into(), json!(window.device));
            }
            if matches!(window.kind, ShareKind::Spout | ShareKind::Lantern) && !window.with_alpha {
                entry.insert("alpha".into(), json!(false));
            }
            if !window.show_cursor {
                entry.insert("cursor".into(), json!(false));
            }
            if window.hide_frame {
                entry.insert("titleBar".into(), json!(false));
            }
            if window.frame_rate != DEFAULT_FPS as i32 {
                entry.insert("fps".into(), json!(window.frame_rate));
            }
            Value::Object(entry)
        })
        .collect();
    Value::Array(list).to_string()
}

// The file sits where other programs of the same user can write to it, so anything odd in it is skipped rather than trusted.
pub(super) fn decode_shares(text: Option<&str>) -> Vec<SharedWindow> {
    let Some(Value::Array(entries)) = text.and_then(|text| serde_json::from_str::<Value>(text).ok()) else { return vec![] };
    let mut shares: Vec<SharedWindow> = Vec::new();
    for entry in entries.iter().filter_map(Value::as_object).take(MAX_SAVED_SHARES) {
        let field = |key: &str| entry.get(key).and_then(Value::as_str).map(str::to_string);
        let Some(kind) = field("kind").and_then(|name| KINDS.iter().find(|(_, known)| *known == name).map(|(kind, _)| *kind)) else { continue };
        let (Some(name), Some(title), Some(process), Some(window_class)) = (field("name"), field("title"), field("process"), field("class")) else {
            continue;
        };
        let device = field("device").unwrap_or_default();
        if [&name, &title, &process, &window_class, &device].iter().any(|value| value.len() > MAX_SAVED_TEXT) || name.is_empty() {
            continue;
        }
        if shares.iter().any(|share| share.feed_name == name) {
            continue;
        }
        let flag = |key: &str| entry.get(key).and_then(Value::as_bool);
        let gpu = matches!(kind, ShareKind::Spout | ShareKind::Lantern);
        let sound = match field("sound").as_deref() {
            _ if gpu || kind == ShareKind::Camera => Sound::Off,
            Some("with") => Sound::With,
            Some("only") => Sound::Only,
            _ => Sound::Off,
        };
        let fps = entry.get("fps").and_then(Value::as_i64).map(|fps| fps as i32).filter(|fps| SHARE_FRAME_RATES.contains(fps));
        let mut window = SharedWindow::new(name, title, process, window_class, kind);
        window.sound = sound;
        window.show_cursor = flag("cursor") != Some(false);
        window.hide_frame = kind == ShareKind::Window && flag("titleBar") == Some(false);
        window.with_alpha = gpu && flag("alpha") != Some(false);
        window.frame_rate = if kind != ShareKind::Camera && sound.picture() { fps.unwrap_or(DEFAULT_FPS as i32) } else { DEFAULT_FPS as i32 };
        if kind == ShareKind::Camera {
            window.device = device;
        }
        shares.push(window);
    }
    shares
}

#[cfg(test)]
mod tests {
    use super::{decode_shares, encode_shares};
    use crate::capture::ShareKind;
    use crate::sharing::tests::lantern_share;
    use crate::sharing::{SharedWindow, Sound};
    use manifold_protocol::control::DEFAULT_FPS;

    fn round_trip(window: SharedWindow) -> SharedWindow {
        let mut loaded = decode_shares(Some(&encode_shares(&[window])));
        assert_eq!(loaded.len(), 1);
        loaded.remove(0)
    }

    #[test]
    fn every_kind_comes_back_as_itself() {
        for kind in [ShareKind::Window, ShareKind::Display, ShareKind::Camera, ShareKind::Spout, ShareKind::Lantern] {
            let loaded = round_trip(SharedWindow::new("Feed".into(), "Title".into(), "app.exe".into(), "Class".into(), kind));
            assert_eq!(loaded.kind, kind);
            assert_eq!((loaded.feed_name.as_str(), loaded.title.as_str(), loaded.process.as_str()), ("Feed", "Title", "app.exe"));
        }
    }

    #[test]
    fn a_window_keeps_its_sound_and_choices() {
        for sound in [Sound::Off, Sound::With, Sound::Only] {
            let mut window = SharedWindow::new("Game".into(), "Game".into(), "game.exe".into(), "Game".into(), ShareKind::Window);
            window.sound = sound;
            window.show_cursor = false;
            window.hide_frame = true;
            window.frame_rate = 60;
            let loaded = round_trip(window);
            assert_eq!(loaded.sound, sound);
            assert!(!loaded.show_cursor && loaded.hide_frame);
            assert_eq!(loaded.frame_rate, if sound.picture() { 60 } else { DEFAULT_FPS as i32 });
        }
    }

    #[test]
    fn a_lantern_share_comes_back_as_lantern_with_its_transparency() {
        for alpha in [true, false] {
            let loaded = round_trip(lantern_share(alpha));
            assert_eq!(loaded.kind, ShareKind::Lantern);
            assert_eq!(loaded.title, "Amayadori");
            assert_eq!(loaded.with_alpha, alpha);
        }
    }

    #[test]
    fn a_saved_lantern_share_never_asks_for_sound() {
        let text = r#"[{"kind":"lantern","name":"Model","title":"Amayadori","process":"","class":"","sound":"only"}]"#;
        let loaded = decode_shares(Some(text));
        assert_eq!(loaded[0].kind, ShareKind::Lantern);
        assert_eq!(loaded[0].sound, Sound::Off);
    }

    #[test]
    fn shares_saved_before_the_kind_field_are_forgotten() {
        let text = r#"[{"name":"Game","title":"Game","process":"game.exe","class":"Game","audio":true,"display":false}]"#;
        assert!(decode_shares(Some(text)).is_empty());
    }
}
