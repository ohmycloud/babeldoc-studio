//! Runs the Rust application directly on the machine's native backend.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(target_os = "linux")]
use nsh_platform_linux as platform;
#[cfg(target_os = "macos")]
use nsh_platform_macos as platform;
#[cfg(target_os = "windows")]
use nsh_platform_windows as platform;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn main() -> impl std::process::Termination {
    env_logger::init();
    let theme = nsh_base::Theme::from_json(include_str!("../theme.json"))
        .expect("the bundled theme is valid");
    platform::run_app(
        platform::AppSource::Rust(
            platform::Root::of::<nsh_app_babeldoc_studio::App>().tokens(theme.into_tokens()),
        ),
        platform::AppOptions {
            title: "BabelDOC Studio".to_owned(),
            app_id: "app.babeldoc.studio".to_owned(),
            size: (1180, 860),
            ..Default::default()
        },
    )
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
fn main() {
    eprintln!("Use nsh run / nsh package for iOS, Android and Web hosts.");
}
