macro_rules! icons {
    ($($name:ident = $file:literal),* $(,)?) => {
        $(pub const $name: &[u8] = include_bytes!(concat!("../../assets/icons/", $file, ".svg"));)*
    };
}

icons! {
    APP_WINDOW = "app-window",
    ARROW_LEFT = "arrow-left",
    CAMERA = "camera",
    CHECK = "check",
    CHEVRON_RIGHT = "chevron-right",
    CIRCLE_ALERT = "circle-alert",
    CLIPBOARD = "clipboard",
    COPY = "copy",
    DOWNLOAD = "download",
    EYE = "eye",
    FINGERPRINT = "fingerprint",
    GAMEPAD = "gamepad-2",
    GAUGE = "gauge",
    GLOBE = "globe",
    IMAGE = "image",
    KEYBOARD = "keyboard",
    LAYERS = "layers",
    MINUS = "minus",
    MONITOR = "monitor",
    MONITOR_SMARTPHONE = "monitor-smartphone",
    PAUSE = "pause",
    PLAY = "play",
    PLUS = "plus",
    POINTER = "mouse-pointer-2",
    SETTINGS = "settings",
    SHIELD_ALERT = "shield-alert",
    SMARTPHONE = "smartphone",
    SQUARE = "square",
    VOLUME = "volume-2",
    WIFI = "wifi",
    WIFI_OFF = "wifi-off",
    BUG = "bug",
    CODE = "code",
    EXTERNAL_LINK = "external-link",
    FILE_TEXT = "file-text",
    HISTORY = "history",
    LOCK = "lock",
    PANEL_BOTTOM = "panel-bottom",
    POWER = "power",
    SHIELD = "shield",
    X = "x",
}

pub const MARK: &[u8] = include_bytes!("../../assets/logo.svg");
