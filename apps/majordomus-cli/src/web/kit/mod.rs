//! The one component kit of the executable's web surfaces: what a panel, a KPI tile, a table
//! or a page head *is*, once, for `/ui` and for the Cockpit (I4537).
//!
//! Before it each surface drew its own: `.mj-card`, `.mj-ui-panel` and the site's `.mj-panel`
//! were three containers, `.mj-stat`, `.mj-ui-kpi` and `.mj-kpi` three tiles, and a fix in one
//! never reached the others. A component here takes plain values and other elements and gives
//! back markup in the vocabulary `share/design/primitives.css` styles; the site's Tera kit
//! (`site/templates/kit/`) emits the same structure, and a test case holds the two together.
//!
//! The structure follows the Flowbite Pro admin shell — page head with actions, stat cards,
//! cards with a head and an action, tables, filter bar, tabs — on this repository's own tokens
//! (`project.ui-uses-flowbite-pro`). No component names a colour or a size.
//!
//! The kit knows no capability. A `/ui` panel or tile says where its value was read from
//! (ADR 0088); `crate::ui::view` is where that citation is added, over these components.

mod data;
mod feedback;
mod forms;
mod frame;
mod gallery;
mod nav;
mod proof;

pub use data::{
    fact, fact_tiles, facts, kpi, kpi_link, kpis, log, meter, table, timeline, Line, Moment, Tile,
};
pub use feedback::{alert, badge, css_word, empty, tag, word_badge};
pub use forms::{filters, search, select, Choice};
pub use frame::{deferred, grid, more, page_head, panel, stack, wide, PageHead, Panel};
pub use gallery::{gallery, Sample};
pub use nav::{breadcrumbs, pagination, tabs, Tab, Window, PER_PAGE};
pub use proof::{components, KitComponent};

#[cfg(test)]
mod properties;
#[cfg(test)]
mod tests;
