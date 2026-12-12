/* The navbar's keyboard and its state, on top of Flowbite's own collapse and dropdowns.

   Flowbite's JavaScript (static/js/flowbite.min.js, copied from the pinned npm package by
   scripts/site-build and loaded before this file by the base layout) opens and closes the
   mobile menu (`data-collapse-toggle`) and every dropdown (`data-dropdown-toggle`): it builds
   one instance per toggle on the window's load event and registers it in
   window.FlowbiteInstances. Nothing here reads those attributes or toggles a menu itself
   (I5154; the design kit's S3 signal refuses a script that does).

   What Flowbite 4.0.2 does not do, and this file adds through the instances' own API:
   - a dropdown's toggle says whether its menu is open (`aria-expanded`); Flowbite's Dropdown
     sets `aria-hidden` on the menu and nothing on the button;
   - Escape closes the open dropdowns and gives the focus back to the button that opened the
     first of them, and, when no dropdown is open, closes the mobile menu where its toggle is
     on screen and focuses that toggle. Flowbite handles Escape only in its drawer, modal and
     tooltip, so a keyboard reader would otherwise be left with nothing to close a menu by;
   - a link followed inside an open dropdown or the open mobile menu closes them. Flowbite
     closes a dropdown on a click outside it, not on a link inside it, so a link to a place on
     the same page (each dropdown's last item, "All N pages in the site map", #site-map-N)
     scrolled the page and left the menu open over what it had scrolled to (I5154).

   /ui and /cockpit wear the same bar and run this file as a byte copy beside their own copy
   of Flowbite's JavaScript (scripts/cockpit-assets). */
(function () {
  'use strict';

  function instances(kind) {
    var registry = window.FlowbiteInstances;
    var all = registry ? registry.getInstances(kind) : null;
    return all ? Object.keys(all).map(function (id) { return all[id]; }) : [];
  }

  function init() {
    var dropdowns = instances('Dropdown');
    dropdowns.forEach(function (d) {
      var button = d._triggerEl;
      button.setAttribute('aria-expanded', d.isVisible() ? 'true' : 'false');
      d.updateOnShow(function () { button.setAttribute('aria-expanded', 'true'); });
      d.updateOnHide(function () { button.setAttribute('aria-expanded', 'false'); });
    });
    // a link followed inside an open menu closes it, before the browser moves to its target,
    // so a same-page target is not covered by the menu that led to it
    document.addEventListener('click', function (event) {
      var link = event.target.closest ? event.target.closest('a[href]') : null;
      if (!link) { return; }
      dropdowns.forEach(function (d) {
        if (d.isVisible() && d._targetEl.contains(link)) { d.hide(); }
      });
      instances('Collapse').forEach(function (c) {
        if (c._visible && c._targetEl.contains(link) && c._triggerEl.offsetParent !== null) {
          c.collapse();
        }
      });
    });
    document.addEventListener('keydown', function (event) {
      if (event.key !== 'Escape') { return; }
      var open = dropdowns.filter(function (d) { return d.isVisible(); });
      if (open.length) {
        open.forEach(function (d) { d.hide(); });
        open[0]._triggerEl.focus();
        return;
      }
      // no dropdown is open: the mobile menu, where its toggle is on screen (it is not at the
      // widths that always show the groups, and there Escape has nothing to close)
      instances('Collapse').forEach(function (c) {
        if (c._visible && c._triggerEl.offsetParent !== null) {
          c.collapse();
          c._triggerEl.focus();
        }
      });
    });
  }

  // Flowbite builds its instances on the window's load event, from a listener it added when
  // its script ran; this script runs after it, so this listener runs after Flowbite's.
  if (document.readyState === 'complete') {
    init();
  } else {
    window.addEventListener('load', init, { once: true });
  }
})();
