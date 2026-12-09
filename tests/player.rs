//! Port of the player tests in test_m12_player_args.py, test_m1_scaffold.py and test_m8_state.py.

use std::path::Path;

use aniworld_cli::models::Stream;
use aniworld_cli::player::{self, build_command, split_args};

fn stream(url: &str, headers: &[(&str, &str)]) -> Stream {
    Stream { url: url.into(), headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() }
}

fn referer_stream() -> Stream {
    stream("https://cdn/x.m3u8", &[("Referer", "https://ref")])
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

const MPV: &str = "mpv";

#[test]
fn command_is_unchanged_without_new_options() {
    let cmd = build_command(Path::new(MPV), &stream("https://cdn/x.m3u8", &[]), None, &[]);
    assert_eq!(cmd, strings(&["mpv", "--no-terminal", "https://cdn/x.m3u8"]));
}

#[test]
fn extra_args_are_appended_before_the_url() {
    let cmd = build_command(Path::new(MPV), &referer_stream(), None, &strings(&["--mute=yes"]));
    assert_eq!(cmd[cmd.len() - 2..], strings(&["--mute=yes", "https://cdn/x.m3u8"]));
}

#[test]
fn headers_and_title_still_work_alongside_extra_args() {
    let cmd = build_command(Path::new(MPV), &referer_stream(), Some("Frieren - S01E01"), &strings(&["--mute=yes"]));
    assert!(!cmd.join(" ").contains("--user-agent="));
    assert!(cmd.contains(&"--http-header-fields=Referer: https://ref".to_string()));
    assert!(cmd.contains(&"--force-media-title=Frieren - S01E01".to_string()));
}

#[test]
fn split_args_unquotes_attached_values_on_every_platform() {
    // On Windows (posix=false) the quotes of --script-opts="a=b,c=d" sit inside the token.
    for posix in [true, false] {
        assert_eq!(split_args(Some(r#"--script-opts="a=b,c=d""#), posix), strings(&["--script-opts=a=b,c=d"]));
        assert_eq!(
            split_args(Some("--geometry=1280x720 --mute=yes"), posix),
            strings(&["--geometry=1280x720", "--mute=yes"])
        );
        assert_eq!(split_args(Some("--mute=yes"), posix), strings(&["--mute=yes"]));
        // A leading `#` is a value, not a comment.
        assert_eq!(split_args(Some("--sub-color #FFFF00 --fs"), posix), strings(&["--sub-color", "#FFFF00", "--fs"]));
    }
}

#[test]
fn split_args_handles_quotes_and_backslashes() {
    let posix = !cfg!(windows);
    assert_eq!(split_args(None, posix), Vec::<String>::new());
    assert_eq!(split_args(Some(""), posix), Vec::<String>::new());
    assert_eq!(split_args(Some("--mute=yes"), posix), strings(&["--mute=yes"]));
    assert_eq!(
        split_args(Some("--geometry=1280x720 --mute=yes"), posix),
        strings(&["--geometry=1280x720", "--mute=yes"])
    );
    assert_eq!(split_args(Some(r#"--script-opts="a=b,c=d""#), posix), strings(&["--script-opts=a=b,c=d"]));
    assert_eq!(split_args(Some(r"--screenshot-dir=/tmp/a\ b"), true), strings(&["--screenshot-dir=/tmp/a b"]));
    // Windows paths keep their backslashes.
    assert_eq!(
        split_args(Some(r#"--screenshot-dir="C:\Users\me\shots" --mute=yes"#), false),
        strings(&[r"--screenshot-dir=C:\Users\me\shots", "--mute=yes"])
    );
}

#[test]
fn player_command_separates_user_agent() {
    let s = stream("https://cdn.example/video.m3u8", &[("Referer", "https://voe.sx/"), ("User-Agent", "UA")]);
    let cmd = build_command(Path::new(MPV), &s, None, &[]);
    assert_eq!(cmd[0], "mpv");
    assert_eq!(cmd.last(), Some(&s.url));
    // User-Agent goes to its dedicated flag (avoids duplicate-header 400s)...
    assert!(cmd.contains(&"--user-agent=UA".to_string()));
    // ...and must not be folded into --http-header-fields.
    let hdr = cmd.iter().find(|a| a.starts_with("--http-header-fields=")).unwrap();
    assert!(hdr.contains("Referer: https://voe.sx/"));
    assert!(!hdr.contains("User-Agent"));
}

#[test]
fn player_command_no_headers() {
    let cmd = build_command(Path::new(MPV), &stream("https://x/y.mp4", &[]), None, &[]);
    assert_eq!(cmd, strings(&["mpv", "--no-terminal", "https://x/y.mp4"]));
}

#[test]
fn frozen_build_prefers_bundled_mpv() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(player::bundled_mpv(dir.path()), None);
    let exe = dir.path().join("mpv").join(if cfg!(windows) { "mpv.exe" } else { "mpv" });
    std::fs::create_dir(dir.path().join("mpv")).unwrap();
    std::fs::write(&exe, b"").unwrap();
    assert_eq!(player::bundled_mpv(dir.path()), Some(exe));
}

#[test]
fn find_mpv_order_is_explicit_then_bundled_then_path() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("mpv")).unwrap();
    let bundled = dir.path().join("mpv").join(if cfg!(windows) { "mpv.exe" } else { "mpv" });
    std::fs::write(&bundled, b"").unwrap();
    let on_path = |name: &str| ["mpv", "my-player"].contains(&name).then(|| Path::new("/bin").join(name));
    let empty_dir = tempfile::tempdir().unwrap();

    assert_eq!(
        player::find_mpv_in(Some("my-player"), Some(dir.path()), on_path),
        Some(Path::new("/bin/my-player").into())
    );
    assert_eq!(player::find_mpv_in(None, Some(dir.path()), on_path), Some(bundled.clone()));
    assert_eq!(player::find_mpv_in(Some(""), Some(dir.path()), on_path), Some(bundled));
    assert_eq!(player::find_mpv_in(None, Some(empty_dir.path()), on_path), Some(Path::new("/bin/mpv").into()));
    assert_eq!(player::find_mpv_in(None, None, on_path), Some(Path::new("/bin/mpv").into()));
    // An explicit player that is not found is an error, not a fallback.
    assert_eq!(player::find_mpv_in(Some("/nonexistent/mpv"), Some(dir.path()), on_path), None);
}

#[cfg(unix)]
#[test]
fn explicit_player_path_is_used() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let mpv = dir.path().join("my-mpv");
    std::fs::write(&mpv, b"").unwrap();
    std::fs::set_permissions(&mpv, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(player::find_mpv(mpv.to_str()), Some(mpv));
    assert_eq!(player::find_mpv(Some("/nonexistent/mpv")), None);
}

#[test]
fn build_command_includes_media_title() {
    let s = stream("https://cdn/x.m3u8", &[("Referer", "https://voe.sx/")]);
    let cmd = build_command(Path::new(MPV), &s, Some("Naruto – S03E12"), &[]);
    assert!(cmd.contains(&"--force-media-title=Naruto – S03E12".to_string()));
    assert_eq!(cmd.last(), Some(&s.url)); // URL stays last
}

#[test]
fn build_command_without_title_unchanged() {
    let cmd = build_command(Path::new(MPV), &stream("https://cdn/x.m3u8", &[]), None, &[]);
    assert_eq!(cmd, strings(&["mpv", "--no-terminal", "https://cdn/x.m3u8"]));
}
