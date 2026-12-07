//! Destinations: the places a menu can lead to, one level below a surface (ADR 0241, I1009).
//!
//! A surface is one mounted site or service; a destination is a screen of the UI or an area
//! of the Cockpit inside one. Each native surface contributes the destinations it already
//! declares — the UI its `SCREENS`, the Cockpit its `areas()` — so this module writes no list
//! of its own: a screen added to `SCREENS` is a destination the day it is added, and a
//! destination is never declared anywhere a surface does not already keep it.
//!
//! A destination's identity is `<surface>/<id>`. Its `id` is derived from its route by one
//! rule for every surface — the path below the surface's mount, and `overview` for the mount
//! itself — so an id and a route cannot disagree.
//!
//! ```
//! use majordomus_cli::web::destination::{answered_elsewhere, native_all};
//! // the destinations are the screens and areas the surfaces already declare
//! let all = native_all();
//! let roadmap = all.iter().find(|d| d.key() == "ui/roadmap").unwrap();
//! assert_eq!(roadmap.route, "/ui/roadmap");
//! // and a shared question relates them across surfaces
//! assert!(answered_elsewhere(roadmap, &all).iter().any(|d| d.key() == "cockpit/plan"));
//! ```

use serde::{Deserialize, Serialize};

use super::model::Topology;

/// The id of the destination at a surface's own mount.
pub const OVERVIEW: &str = "overview";

/// One place a menu can lead to.
///
/// ```
/// use majordomus_cli::web::destination::Destination;
/// let d = Destination {
///     surface: "ui".into(),
///     id: "roadmap".into(),
///     route: "/ui/roadmap".into(),
///     label: "Roadmap".into(),
///     answers: None,
///     question: Some("work-tracking".into()),
/// };
/// assert_eq!(d.key(), "ui/roadmap");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Destination {
    /// The surface it belongs to, by the topology's id.
    pub surface: String,
    /// Unique within its surface: the route below the surface's mount, `overview` at the mount.
    pub id: String,
    /// Where it answers.
    pub route: String,
    /// What a menu calls it.
    pub label: String,
    /// One line: what a reader finds there, when the surface says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answers: Option<String>,
    /// The operational area of the Why catalogue it serves (`.ai/repo/why/areas/<slug>.md`):
    /// destinations of different surfaces that carry the same one answer the same question.
    /// Absent, it relates to nothing, which is reported and not refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub question: Option<String>,
}

impl Destination {
    /// The identity across the topology: `<surface>/<id>`.
    ///
    /// ```
    /// use majordomus_cli::web::destination::native_all;
    /// let all = native_all();
    /// assert!(all.iter().any(|d| d.key() == "ui/roadmap"));
    /// assert!(all.iter().any(|d| d.key() == "cockpit/plan"));
    /// ```
    pub fn key(&self) -> String {
        format!("{}/{}", self.surface, self.id)
    }
}

/// The id a route has below a mount, by the one rule every surface follows; `None` when the
/// route is not under the mount at all.
///
/// ```
/// use majordomus_cli::web::destination::id_below;
/// assert_eq!(id_below("/ui", "/ui").as_deref(), Some("overview"));
/// assert_eq!(id_below("/ui", "/ui/roadmap").as_deref(), Some("roadmap"));
/// assert_eq!(id_below("/ui", "/uix/roadmap"), None);
/// assert_eq!(id_below("/ui", "/cockpit/plan"), None);
/// ```
pub fn id_below(mount: &str, route: &str) -> Option<String> {
    let rest = route.strip_prefix(mount)?;
    if rest.is_empty() || rest == "/" {
        return Some(OVERVIEW.to_string());
    }
    let rest = rest.strip_prefix('/')?;
    Some(rest.trim_end_matches('/').to_string())
}

/// Every destination a native surface contributes, whether or not this process serves it.
///
/// ```
/// use majordomus_cli::web::destination::{native_all, OVERVIEW};
/// let all = native_all();
/// // each surface has the destination at its own mount
/// assert!(all.iter().any(|d| d.surface == "ui" && d.id == OVERVIEW && d.route == "/ui"));
/// assert!(all.iter().any(|d| d.surface == "cockpit" && d.id == OVERVIEW && d.route == "/cockpit"));
/// ```
pub fn native_all() -> Vec<Destination> {
    let ui = crate::ui::SCREENS.iter().map(|s| Destination {
        surface: crate::ui::SURFACE.to_string(),
        id: id_below(crate::ui::PREFIX, s.route).expect("every UI screen is under the UI's mount"),
        route: s.route.to_string(),
        label: s.title.to_string(),
        answers: Some(s.answers.to_string()),
        question: s.question.map(str::to_string),
    });
    let cockpit = crate::cockpit::nav::areas().iter().map(|a| Destination {
        surface: crate::cockpit::SURFACE.to_string(),
        id: a.id.to_string(),
        route: a.href.to_string(),
        label: a.label.to_string(),
        answers: None,
        question: a.question.map(str::to_string),
    });
    ui.chain(cockpit).collect()
}

/// The destinations of the surfaces a topology holds, ordered by surface and id: a surface
/// the topology does not hold contributes nothing, so a narrowed topology narrows these too.
///
/// ```
/// use majordomus_cli::web::{destination, discover::{self, Runtime}, Topology};
/// let full = Topology::new(discover::native(Runtime::full()));
/// let all = destination::of(&full);
/// assert!(all.iter().any(|d| d.surface == "ui"));
/// // ordered by surface, then id
/// assert!(all.windows(2).all(|w| (&w[0].surface, &w[0].id) <= (&w[1].surface, &w[1].id)));
/// let no_ui = full.select(&[], &["ui".to_string()]);
/// assert!(destination::of(&no_ui).iter().all(|d| d.surface != "ui"));
/// ```
pub fn of(topology: &Topology) -> Vec<Destination> {
    let mut out: Vec<Destination> = native_all()
        .into_iter()
        .filter(|d| topology.get(&d.surface).is_some())
        .collect();
    crate::order::canonical(&mut out);
    out
}

/// Filed under its surface and read by its id, which is unique within the surface: the
/// canonical order every listing of destinations shares.
impl crate::order::Ordered for Destination {
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        crate::order::OrderKey {
            group: Some(&self.surface),
            rank: crate::order::OrderKey::UNRANKED,
            label: &self.id,
            identity: &self.id,
        }
    }
}

/// Where else a destination's question is answered: the destinations of *other* surfaces
/// that carry the same key, in the order given. Empty for a destination with no key.
///
/// ```
/// use majordomus_cli::web::destination::{answered_elsewhere, native_all};
/// let all = native_all();
/// let roadmap = all.iter().find(|d| d.key() == "ui/roadmap").unwrap();
/// let elsewhere: Vec<String> = answered_elsewhere(roadmap, &all).iter().map(|d| d.key()).collect();
/// assert!(elsewhere.contains(&"cockpit/plan".to_string()));
/// assert!(elsewhere.iter().all(|k| !k.starts_with("ui/")));
/// ```
pub fn answered_elsewhere<'a>(d: &Destination, all: &'a [Destination]) -> Vec<&'a Destination> {
    match &d.question {
        None => Vec::new(),
        Some(q) => all
            .iter()
            .filter(|o| o.surface != d.surface && o.question.as_ref() == Some(q))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Every UI screen and every Cockpit area is a destination, and nothing else is.
    #[test]
    fn the_destinations_are_the_screens_and_the_areas() {
        let all = native_all();
        let ui: Vec<_> = all
            .iter()
            .filter(|d| d.surface == crate::ui::SURFACE)
            .collect();
        let cockpit: Vec<_> = all
            .iter()
            .filter(|d| d.surface == crate::cockpit::SURFACE)
            .collect();
        assert_eq!(ui.len(), crate::ui::SCREENS.len());
        assert_eq!(cockpit.len(), crate::cockpit::nav::areas().len());
        assert_eq!(all.len(), ui.len() + cockpit.len());
        for (d, s) in ui.iter().zip(crate::ui::SCREENS) {
            assert_eq!((d.route.as_str(), d.label.as_str()), (s.route, s.title));
        }
    }

    /// A route is a destination of a mount only when it is the mount or below it: a route
    /// elsewhere, and one that merely starts with the mount's letters, are not.
    #[test]
    fn an_id_is_the_route_below_its_mount_and_nothing_else_has_one() {
        assert_eq!(id_below("/ui", "/ui").as_deref(), Some(OVERVIEW));
        assert_eq!(id_below("/ui", "/ui/").as_deref(), Some(OVERVIEW));
        assert_eq!(id_below("/ui", "/ui/roadmap").as_deref(), Some("roadmap"));
        assert_eq!(id_below("/ui", "/ui/roadmap/").as_deref(), Some("roadmap"));
        assert_eq!(id_below("/ui", "/ui/a/b").as_deref(), Some("a/b"));
        assert_eq!(id_below("/ui", "/cockpit/plan"), None);
        assert_eq!(id_below("/ui", "/uix/roadmap"), None);
    }

    /// `<surface>/<id>` is unique across the topology.
    #[test]
    fn every_destination_key_is_unique() {
        let all = native_all();
        let keys: BTreeSet<_> = all.iter().map(Destination::key).collect();
        assert_eq!(keys.len(), all.len(), "a key is declared twice");
    }

    /// The Cockpit writes its ids by hand; they follow the rule the UI's are derived by, so
    /// one rule names every destination.
    #[test]
    fn every_cockpit_area_id_is_its_route_below_the_mount() {
        for a in crate::cockpit::nav::areas() {
            assert_eq!(
                id_below(crate::cockpit::PREFIX, a.href).as_deref(),
                Some(a.id),
                "area {} at {}",
                a.id,
                a.href
            );
        }
    }

    /// Every question a destination carries is an operational area the Why catalogue
    /// declares, so the key relating the surfaces is a vocabulary the repository keeps once.
    #[test]
    fn every_question_is_an_area_of_the_why_catalogue() {
        let areas =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.ai/repo/why/areas");
        for d in native_all() {
            if let Some(q) = &d.question {
                assert!(
                    areas.join(format!("{q}.md")).is_file(),
                    "{} names the question {q}, which .ai/repo/why/areas does not declare",
                    d.key()
                );
            }
        }
    }

    /// The key relates surfaces: the UI's roadmap and the Cockpit's plan answer the same
    /// question, and a destination is never answered elsewhere by its own surface.
    #[test]
    fn a_shared_question_relates_the_surfaces() {
        let all = native_all();
        let key = |k: &str| all.iter().find(|d| d.key() == k).expect(k);
        let elsewhere: Vec<String> = answered_elsewhere(key("ui/roadmap"), &all)
            .iter()
            .map(|d| d.key())
            .collect();
        assert!(
            elsewhere.contains(&"cockpit/plan".to_string()),
            "{elsewhere:?}"
        );
        assert!(elsewhere.iter().all(|k| k.starts_with("cockpit/")));
        assert!(answered_elsewhere(key("cockpit/api"), &all).is_empty());
    }

    /// A topology without a surface carries none of its destinations.
    #[test]
    fn a_narrowed_topology_narrows_its_destinations() {
        let full = Topology::new(super::super::discover::native(
            super::super::discover::Runtime::full(),
        ));
        let both = of(&full);
        assert!(both.iter().any(|d| d.surface == crate::ui::SURFACE));
        assert!(both.iter().any(|d| d.surface == crate::cockpit::SURFACE));
        let no_ui = full.select(&[], &[crate::ui::SURFACE.to_string()]);
        assert!(of(&no_ui).iter().all(|d| d.surface != crate::ui::SURFACE));
    }
}
