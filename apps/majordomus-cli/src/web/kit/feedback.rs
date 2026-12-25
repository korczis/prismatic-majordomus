//! What state something is in, and what to say when there is nothing to show.

use crate::cockpit::html::{el, El};
use crate::design::DesignSystem;

/// A status word on its colour, shown as well as coloured, so the state is never carried by
/// colour alone.
pub fn badge(status: &str, label: impl Into<String>) -> El {
    el("span")
        .class(format!("mj-badge mj-badge--{}", css_word(status)))
        .child(el("span").class("mj-badge-dot").attr("aria-hidden", "true"))
        .text(label)
}

/// A badge for a status word that arrived as *data* rather than one this code chose. Filed
/// under a status by the design declaration it carries that status's colour; filed under
/// nothing it is a plain [`tag`], so an arbitrary word never wears a meaning nobody gave it.
pub fn word_badge(word: &str) -> El {
    let filed = DesignSystem::compiled()
        .ok()
        .is_some_and(|d| d.role_of_state(&css_word(word)).is_some());
    if filed {
        badge(word, word)
    } else {
        tag(word)
    }
}

/// A neutral word: a kind, an encoding, a tag.
pub fn tag(label: impl Into<String>) -> El {
    el("span").class("mj-tag").text(label)
}

/// A sentence with a status: `ok`, `warn`, `fail`, `info`. A failure interrupts a screen
/// reader; anything else waits its turn.
pub fn alert(level: &str, message: impl Into<String>) -> El {
    el("div")
        .class(format!("mj-alert mj-alert--{}", css_word(level)))
        .attr("role", if level == "fail" { "alert" } else { "status" })
        .text(message)
}

/// What was looked for and is not there.
pub fn empty(message: impl Into<String>) -> El {
    el("p").class("mj-empty").text(message)
}

/// A class-safe form of a status word: lowercase ASCII letters, digits and dashes, so a word
/// from data can never build a class name that is not one.
pub fn css_word(word: &str) -> String {
    if word.is_empty() {
        return "unknown".into();
    }
    word.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}
