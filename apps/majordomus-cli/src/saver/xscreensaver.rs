//! What XScreenSaver must be told about the saver, derived from the command itself.
//!
//! XScreenSaver's settings dialog reads one XML file per display mode and draws its controls
//! from it, and desktops built on the same protocol (MATE's and Xfce's screensavers) read a
//! desktop entry. Neither is written by hand here: the options, their defaults and their help
//! are the `saver` command's own arguments, and the scenes are the ones the saver has. A new
//! scene or a changed default reaches the dialog by itself.

use std::sync::Arc;

use clap::{Arg, ArgAction, Command};
use serde_json::Value;

use crate::capability::scripted::Scripted;

/// The name the mode is installed under: the executable answers to it as `majordomus saver`.
pub(crate) const PROGRAM: &str = "majordomus-saver";

/// The arguments a person sets in a dialog, with the range its control offers. Everything else
/// the command takes is for a terminal or a test. An argument named here that the command no
/// longer has fails the test below.
const OFFERED: [(&str, Control); 3] = [
    ("cycle", (0, 600)),
    ("interval", (5, 600)),
    ("fps", (1, 60)),
];

/// The least and the most a slider offers.
type Control = (u32, u32);

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if c.is_ascii() => out.push(c),
            // the format's own files are Latin-1, and its reader is not known to take more
            _ => out.push('?'),
        }
    }
    out
}

fn help(arg: &Arg) -> String {
    let text = arg.get_help().map(|h| h.to_string()).unwrap_or_default();
    // a range or a list in brackets repeats what the control shows
    let text = text.split(" (").next().unwrap_or_default();
    escape(text.split([':', ';']).next().unwrap_or_default())
}

fn default(arg: &Arg) -> String {
    let value = arg.get_default_values().first();
    value
        .map(|v| escape(&v.to_string_lossy()))
        .unwrap_or_default()
}

fn find<'a>(command: &'a Command, long: &str) -> Option<&'a Arg> {
    command
        .get_arguments()
        .find(|a| a.get_long() == Some(long) && matches!(a.get_action(), ArgAction::Set))
}

/// A path as one word of the shell-syntax line a screensaver keeps.
fn word(path: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+@:,".contains(c);
    if !path.is_empty() && path.chars().all(plain) {
        path.to_string()
    } else {
        format!("'{}'", path.replace('\'', "'\\''"))
    }
}

/// The line that adds the mode to a person's `programs` list.
pub(crate) fn program_line(program: &str, repo: &str) -> String {
    format!("{} --root --repo {}", word(program), word(repo))
}

/// One slider of the dialog.
fn slider(id: &str, arg: &str, label: &str, (low, high): (&str, &str), default: &str) -> String {
    format!(
        "  <number id=\"{id}\" type=\"slider\" arg=\"{arg}%\"\n          \
         _label=\"{label}\" _low-label=\"{low}\" _high-label=\"{high}\"\n          \
         low=\"{low}\" high=\"{high}\" default=\"{default}\"/>\n\n"
    )
}

/// The settings dialog's description of the mode: the command's options, the scenes there are,
/// and every setting a scene declares.
pub(crate) fn xml(command: &Command, scenes: &[Arc<Scripted>], repo: &str) -> String {
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>\n\n\
         <screensaver name=\"{PROGRAM}\" _label=\"Majordomus\">\n\n  \
         <command arg=\"--root\"/>\n  <command arg=\"--repo {}\"/>\n\n",
        escape(&word(repo))
    );
    for (long, (low, high)) in OFFERED {
        let Some(arg) = find(command, long) else {
            continue;
        };
        let ends = (low.to_string(), high.to_string());
        let (label, option) = (help(arg), format!("--{long} "));
        out.push_str(&slider(
            long,
            &option,
            &label,
            (&ends.0, &ends.1),
            &default(arg),
        ));
    }
    // the option that is the default passes no argument
    out.push_str(
        "  <select id=\"scene\">\n    <option id=\"turn\" _label=\"Every scene in turn\"/>\n",
    );
    for s in scenes {
        let (name, title) = (escape(s.name()), escape(&s.definition.title));
        out.push_str(&format!(
            "    <option id=\"{name}\" _label=\"Start with {title}\" arg-set=\"--scene {name}\"/>\n"
        ));
    }
    out.push_str("  </select>\n\n");
    for s in scenes {
        for (key, setting) in &s.definition.config {
            let number = |field: &str| setting.get(field).filter(|v| v.is_number());
            // what is no bounded number has no control this format could draw
            let (Some(low), Some(high)) = (number("minimum"), number("maximum")) else {
                continue;
            };
            let title = setting.get("title").and_then(Value::as_str).unwrap_or(key);
            let name = escape(&format!("{}.{key}", s.name()));
            let label = escape(&format!("{}: {title}", s.definition.title));
            let ends = (low.to_string(), high.to_string());
            let default = escape(&setting["default"].to_string());
            let option = format!("--set {name}=");
            out.push_str(&slider(
                &name,
                &option,
                &label,
                (&ends.0, &ends.1),
                &default,
            ));
        }
    }
    let about = command.get_about().map(|a| a.to_string());
    out.push_str(&format!(
        "  <_description>\n{}.\n  </_description>\n</screensaver>\n",
        escape(about.unwrap_or_default().trim_end_matches('.'))
    ));
    out
}

/// The desktop entry of the mode; `program` is where the executable is.
pub(crate) fn desktop_entry(command: &Command, program: &str, repo: &str) -> String {
    let about = command.get_about().map(|a| a.to_string());
    format!(
        "[Desktop Entry]\nType=Application\nName=Majordomus\nComment={}\nExec={}\n\
         TryExec={program}\nStartupNotify=false\nTerminal=false\nCategories=Screensaver;\n",
        about.unwrap_or_default().replace('\n', " "),
        program_line(program, repo)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    fn saver() -> Command {
        crate::cli::Cli::command()
            .find_subcommand("saver")
            .expect("the saver command")
            .clone()
    }

    #[test]
    fn every_offered_argument_is_the_commands_own_and_its_default_is_in_range() {
        let command = saver();
        for (long, (low, high)) in OFFERED {
            let arg = find(&command, long).unwrap_or_else(|| panic!("--{long} is gone"));
            assert!(!help(arg).is_empty(), "--{long} has no help");
            let default: u32 = default(arg).parse().expect("a number");
            assert!((low..=high).contains(&default), "--{long} {default}");
        }
        for long in ["root", "scene", "set", "repo"] {
            let mut arguments = command.get_arguments();
            assert!(
                arguments.any(|a| a.get_long() == Some(long)),
                "--{long} is gone"
            );
        }
    }

    #[test]
    fn every_scene_and_every_bounded_setting_is_offered_and_nothing_is_written_by_hand() {
        let scenes = crate::saver::testing::scenes();
        let text = xml(&saver(), &scenes, "/srv/a repo");
        for s in &scenes {
            let name = s.name();
            assert!(
                text.contains(&format!("arg-set=\"--scene {name}\"")),
                "{name}"
            );
            for key in s.definition.config.keys() {
                assert!(
                    text.contains(&format!("arg=\"--set {name}.{key}=%\"")),
                    "{name}.{key}"
                );
            }
        }
        assert!(text.contains("<command arg=\"--repo '/srv/a repo'\"/>"));
        assert!(text.contains("<command arg=\"--root\"/>"));
        assert!(text.is_ascii() && text.ends_with("</screensaver>\n"));
    }

    #[test]
    fn the_desktop_entry_starts_the_program_on_the_given_window() {
        let entry = desktop_entry(&saver(), "/opt/bin/majordomus-saver", "/srv/repo");
        assert!(entry.contains("\nExec=/opt/bin/majordomus-saver --root --repo /srv/repo\n"));
        assert!(entry.contains("\nCategories=Screensaver;\n"));
    }
}
