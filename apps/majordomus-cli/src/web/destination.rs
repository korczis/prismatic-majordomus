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

use serde::{Deserialize, Serialize};

use super::model::Topology;

/// The id of the destination at a surface's own mount.
pub const OVERVIEW: &str = "overview";

/// One place a menu can lead to.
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
}

impl Destination {
    /// The identity across the topology: `<surface>/<id>`.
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
pub fn native_all() -> Vec<Destination> {
    let ui = crate::ui::SCREENS.iter().map(|s| Destination {
        surface: crate::ui::SURFACE.to_string(),
        id: id_below(crate::ui::PREFIX, s.route).expect("every UI screen is under the UI's mount"),
        route: s.route.to_string(),
        label: s.title.to_string(),
        answers: Some(s.answers.to_string()),
    });
    let cockpit = crate::cockpit::nav::areas().iter().map(|a| Destination {
        surface: crate::cockpit::SURFACE.to_string(),
        id: a.id.to_string(),
        route: a.href.to_string(),
        label: a.label.to_string(),
        answers: None,
    });
    ui.chain(cockpit).collect()
}

/// The destinations of the surfaces a topology holds, ordered by surface and id: a surface
/// the topology does not hold contributes nothing, so a narrowed topology narrows these too.
pub fn of(topology: &Topology) -> Vec<Destination> {
    let mut out: Vec<Destination> = native_all()
        .into_iter()
        .filter(|d| topology.get(&d.surface).is_some())
        .collect();
    out.sort_by(|a, b| a.surface.cmp(&b.surface).then_with(|| a.id.cmp(&b.id)));
    out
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
