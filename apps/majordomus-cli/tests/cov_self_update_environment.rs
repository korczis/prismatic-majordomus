//! What the follower and `self update` read from the process environment (I2720, I2721): a
//! machine's override and check interval, and a `PATH` on which neither git nor sh can be
//! found. This is its own test binary, with one test, because it changes its own process's
//! environment, which the library's parallel unit tests must never see.

use std::path::Path;

use majordomus_cli::release::follow::{checkout_dirty, Follow, FollowConfig, Mode, Override};
use majordomus_cli::release::self_update::{apply, Installation};

#[test]
fn the_environment_narrows_the_mode_and_a_path_without_tools_is_named() {
    // a machine's override, and its interval, read from the environment
    std::env::set_var("MAJORDOMUS_SELF_UPDATE", "check");
    assert_eq!(Override::from_env(), Some(Override::Check));
    std::env::set_var("MAJORDOMUS_SELF_UPDATE", "on");
    assert_eq!(Override::from_env(), None, "not a spelling: no override");
    std::env::remove_var("MAJORDOMUS_SELF_UPDATE");

    std::env::set_var("MAJORDOMUS_SELF_UPDATE_INTERVAL", " 90 ");
    let mode = Mode::resolve(&FollowConfig::default(), None);
    assert_eq!((mode.follow, mode.interval_seconds), (Follow::Stable, 90));
    // zero and nonsense leave the declaration's interval
    for word in ["0", "soon"] {
        std::env::set_var("MAJORDOMUS_SELF_UPDATE_INTERVAL", word);
        let mode = Mode::resolve(&FollowConfig::default(), None);
        assert_eq!(mode.interval_seconds, 300, "{word}");
    }
    std::env::remove_var("MAJORDOMUS_SELF_UPDATE_INTERVAL");

    // a PATH on which neither git nor sh can be found: the checkout's state is unknown, and
    // the installer did not run, which the report says
    let dir = tempfile::tempdir().unwrap();
    let saved = std::env::var_os("PATH");
    std::env::set_var("PATH", dir.path().join("no-tools-here"));
    let dirty = checkout_dirty(dir.path());
    let at = Installation {
        prefix: dir.path().join("p"),
        install_dir: dir.path().join("b"),
        tree: dir.path().join("p/versions/0.9.0"),
        version: "0.9.0".into(),
    };
    let ran = apply(Path::new("install.sh"), "v1.0.0", &at, false);
    match saved {
        Some(path) => std::env::set_var("PATH", path),
        None => std::env::remove_var("PATH"),
    }
    assert_eq!(dirty, None, "git could not be run");
    assert_eq!(ran.status, None);
    assert!(
        ran.output
            .iter()
            .any(|l| l.starts_with("sh could not be run")),
        "{:?}",
        ran.output
    );
}
