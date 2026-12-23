#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use dioxus::prelude::*;

const HEAD: &str = concat!(
    r#"<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<style>html,body{background:#120d14;color:#f8f1ee;margin:0}</style>"#,
    "<script>",
    include_str!("background.js"),
    include_str!("insets.js"),
    include_str!("motion.js"),
    "</script>"
);

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,rustify=info")).init();
    LaunchBuilder::new().with_cfg(window_config()).launch(rustify::ui::Root);
}

#[cfg(feature = "desktop")]
fn window_config() -> dioxus::desktop::Config {
    use dioxus::desktop::{Config, LogicalSize, WindowBuilder, icon_from_memory};
    let window = WindowBuilder::new()
        .with_title("Rustify")
        .with_inner_size(LogicalSize::new(1320.0, 860.0))
        .with_min_inner_size(LogicalSize::new(360.0, 560.0));
    Config::new()
        .with_window(window)
        .with_icon(icon_from_memory(include_bytes!("../assets/icon-256.png")).expect("Icon"))
        .with_menu(None)
        .with_background_color((18, 13, 20, 255))
        .with_custom_head(HEAD.into())
}

#[cfg(all(feature = "mobile", not(feature = "desktop")))]
fn window_config() -> dioxus::mobile::Config {
    dioxus::mobile::Config::new().with_background_color((18, 13, 20, 255)).with_custom_head(HEAD.into())
}
