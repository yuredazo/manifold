use super::{SHARE_FRAME_RATES, SharedWindow};
use crate::capture::ShareKind;
use manifold_protocol::control::DEFAULT_FPS;
use serde_json::{Map, Value, json};

const MAX_SAVED_SHARES: usize = 32;
const MAX_SAVED_TEXT: usize = 512;

pub(super) fn encode_shares(shares: &[SharedWindow]) -> String {
    let list: Vec<Value> = shares
        .iter()
        .map(|window| {
            let mut entry = Map::new();
            entry.insert("name".into(), json!(window.feed_name));
            entry.insert("title".into(), json!(window.title));
            entry.insert("process".into(), json!(window.process));
            entry.insert("class".into(), json!(window.window_class));
            entry.insert("audio".into(), json!(window.with_audio));
            entry.insert("display".into(), json!(window.kind == ShareKind::Display));
            if window.kind == ShareKind::Camera {
                entry.insert("camera".into(), json!(true));
                entry.insert("device".into(), json!(window.device));
            }
            if matches!(window.kind, ShareKind::Spout | ShareKind::Lantern) {
                entry.insert(if window.kind == ShareKind::Spout { "spout" } else { "lantern" }.into(), json!(true));
                if !window.with_alpha {
                    entry.insert("alpha".into(), json!(false));
                }
            }
            if window.sound_only {
                entry.insert("soundOnly".into(), json!(true));
            }
            if !window.show_cursor {
                entry.insert("cursor".into(), json!(false));
            }
            if window.kind == ShareKind::Window {
                entry.insert("titleBar".into(), json!(!window.hide_frame));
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
        let (Some(name), Some(title), Some(process), Some(window_class)) = (field("name"), field("title"), field("process"), field("class")) else {
            continue;
        };
        if [&name, &title, &process, &window_class].iter().any(|value| value.len() > MAX_SAVED_TEXT) || name.is_empty() {
            continue;
        }
        if shares.iter().any(|share| share.feed_name == name) {
            continue;
        }
        let flag = |key: &str| entry.get(key).and_then(Value::as_bool);
        let device = field("device");
        if device.as_ref().is_some_and(|device| device.len() > MAX_SAVED_TEXT) {
            continue;
        }
        let camera = flag("camera") == Some(true);
        let spout = !camera && flag("spout") == Some(true);
        let lantern = !camera && !spout && flag("lantern") == Some(true);
        let gpu = spout || lantern;
        let sound_only = flag("soundOnly") == Some(true) && !camera && !gpu;
        let kind = if camera {
            ShareKind::Camera
        } else if spout {
            ShareKind::Spout
        } else if lantern {
            ShareKind::Lantern
        } else if flag("display") == Some(true) {
            ShareKind::Display
        } else {
            ShareKind::Window
        };
        let fps = entry.get("fps").and_then(Value::as_i64).map(|fps| fps as i32).filter(|fps| SHARE_FRAME_RATES.contains(fps));
        let mut window = SharedWindow::new(name, title, process, window_class, (flag("audio") == Some(true) || sound_only) && !camera && !gpu, kind);
        window.sound_only = sound_only;
        window.show_cursor = flag("cursor") != Some(false);
        window.hide_frame = kind == ShareKind::Window && flag("titleBar") == Some(false);
        window.with_alpha = gpu && flag("alpha") != Some(false);
        window.frame_rate = if !camera && !sound_only { fps.unwrap_or(DEFAULT_FPS as i32) } else { DEFAULT_FPS as i32 };
        window.device = device.unwrap_or_default();
        shares.push(window);
    }
    shares
}

#[cfg(test)]
mod tests {
    use super::{decode_shares, encode_shares};
    use crate::capture::ShareKind;
    use crate::sharing::tests::lantern_share;

    #[test]
    fn a_lantern_share_comes_back_as_lantern_with_its_transparency() {
        for alpha in [true, false] {
            let loaded = decode_shares(Some(&encode_shares(&[lantern_share(alpha)])));
            assert_eq!(loaded.len(), 1);
            assert_eq!(loaded[0].kind, ShareKind::Lantern);
            assert_eq!(loaded[0].title, "Amayadori");
            assert_eq!(loaded[0].with_alpha, alpha);
            assert!(!loaded[0].with_audio);
        }
    }

    #[test]
    fn a_saved_lantern_share_never_asks_for_sound() {
        let text = r#"[{"name":"Model","title":"Amayadori","process":"","class":"","audio":true,"soundOnly":true,"lantern":true}]"#;
        let loaded = decode_shares(Some(text));
        assert_eq!(loaded[0].kind, ShareKind::Lantern);
        assert!(!loaded[0].with_audio && !loaded[0].sound_only);
    }
}
