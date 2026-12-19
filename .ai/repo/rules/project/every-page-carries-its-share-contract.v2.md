---
id: project.every-page-carries-its-share-contract
version: 2
kind: rule
title: Every page the build publishes is classified, and every content page carries the full share contract in its head
description: Every HTML file of the built site is a content page, a redirect, an error page or a page of a mount another generator writes, by a rule derived from the tree and the declarations that compose it. A content page carries one title, description and canonical, the full Open Graph and Twitter set with an image whose declared type and size are the served asset's, a locale agreeing with its language and its hreflang alternates, a title and description no longer than a preview shows, JSON-LD that agrees with the head, and the site's identity (colours, author, licence, manifest, touch icon); scripts/lib/share-check.mjs refuses one that does not, through scripts/site-check, before the site is published.
statement: Hold the built site, not its templates, to one share contract on every page; a page added anywhere inherits it without being listed, and a page that breaks it stops the publication.
status: active
class: blocking
depends_on: [project.homepage-tells-a-declared-story@2, project.derived-once@1]
tags: [web, seo, social, projections, publication]

x-majordomus:
  tests: [scripts/lib/share-check.test.mjs, scripts/lib/page-head.test.mjs, test/cases/4864_every_page_carries_its_share_contract.sh]
---

# Rationale

On 2026-11-29 the owner ordered that every page of majordomus.dev be optimised for search and
carry Open Graph and Twitter tags to the full extent, so that a link shared on X, LinkedIn or
Facebook previews well, and that this be enforced. Measured the same day on the published site
(gh-pages 637a6ef32db): every page named one image with no type, size or alt; no page named
its Open Graph locale or a Twitter title or description; the homepage's og:title was the bare
product name; and the 404 page named the homepage as its canonical, which tells a search engine
that every missing address is a copy of the homepage. Nothing read a page's share metadata, so
none of this was anybody's finding.

The tags are written by templates, but a template is not what is shared: the i18n pass rewrites
every page after the template, and a mount another generator writes carries no template of the
site at all. A rule held to the templates would pass while the published head was wrong. This
one is held to the built tree, parsed as a crawler or a link preview receives it.

Version 2 (I4871) adds what a template cannot write at all. On 2026-12-18 the owner ordered that
every route carry every social, search and preview tag there is, derived and enforced. Measured
that day on a build of 6,825 pages: none carried structured data, a theme colour, a manifest, a
touch icon, an author, a licence or a robots preview directive; 4,411 titles were over 70
characters and 4,044 descriptions over 200; and 276 indexable pages shared a title with another.

# Required behaviour

Every HTML file of the built tree has exactly one class, derived and never listed:

- **foreign**: below a mount another generator writes, as the web topology composes it
  (`docs/generated/web.json`, the static directories published beside the site) or the
  publication holds it as a snapshot (`.ai/repo/ci/pages.yaml` `snapshots`). Counted by mount and
  held to nothing yet; I4872 brings them under the contract.
- **redirect**: a Zola alias, known by its head's `<title>Redirect</title>`. Its refresh target is
  a content page the build holds; it is never in the sitemap.
- **error**: `404.html` in any language. Noindex, no canonical, no `og:url`, never in the sitemap.
- **content**: every other file, a new one included. A file with no head contract is a content
  page that fails, never a file that is skipped.

A content page carries exactly one non-empty `<title>`, `description`, `canonical`, `og:title`,
`og:description`, `og:type`, `og:url`, `og:site_name`, `og:locale`, `og:image`, `og:image:type`,
`og:image:width`, `og:image:height`, `og:image:alt`, `twitter:card`, `twitter:title`,
`twitter:description`, `twitter:image` and `twitter:image:alt`, and at most one robots meta.
`og:locale:alternate` may repeat, one per other locale. A meta key is one key whichever of `name`
and `property` spells it.

- The canonical is absolute, on the origin `site/config.toml` declares, resolves to a content
  page of the build whose own canonical is itself, in the page's own language, indexable when the
  page is, and names a language's homepage only from that homepage. `og:url` is the canonical.
- `og:image` and `twitter:image` resolve to a file of the build whose bytes are an image;
  `og:image:type`, `og:image:width` and `og:image:height` are what those bytes say, and the URL's
  extension serves that same type; no share asset is larger than 500 kB (the target is 300 kB,
  reported).
- A page that is its own canonical names a photo no other page of its language names (I4870). The
  photo shows the page's own name, in its language, on a card that a person of the house holds, so
  a link tells its reader which page it is before it is opened. Its text leaves free what a hand or
  a stand covers.
- `og:locale` is the locale `site/i18n/languages.json` maps the page's language to, and the
  `og:locale:alternate` set is exactly the locales of its hreflang alternates. A page that is
  its own canonical names alternates whenever the site declares more than one language, names
  itself among them, names one href per language, and each alternate is on the site's origin,
  exists, is in the language it claims and names the page back; an `x-default` is a content page.
- No title, description, Open Graph or Twitter text carries a raw tag, Markdown (code spans,
  emphasis, link syntax), a template marker, an unresolved translation placeholder, a
  credential-shaped token, a loopback address, a local path or a `file:` URL, and no head
  element is malformed.
- The `<title>`, `og:title`, `description` and `og:description` are no longer than
  `site/data/page-head.json` `limits` allows. A homepage's title is the product sentence
  (project.homepage-tells-a-declared-story) and is never cut. No two indexable pages that are
  their own canonical carry one title in one language.
- An indexable page's robots meta says `max-image-preview:large`; a noindex page keeps `noindex`
  as it is. Every content page names one `theme-color` per colour scheme in `#rrggbb`,
  `application-name`, `author`, and a `license`, a `manifest` (whose icons are the sizes it
  declares) and an `apple-touch-icon` that the build holds.
- Every content page carries one JSON-LD script that parses. Its `url` is the canonical, its
  `name`, `description`, `image` and `inLanguage` are the head's, its type is one
  `site/data/page-head.json` `types` declares, and `og:type` is `article` exactly when that type
  is an article. Its breadcrumb is the canonical's own ancestors that the build holds, from the
  language's homepage down. A homepage names the WebSite and its SoftwareSourceCode. A date is an
  ISO 8601 date from the page's own record, never the build's. An offer, a price, a rating or a
  review is refused, because no page of the site shows one.
- Every sitemap entry is on the site's origin and is an indexable content page whose canonical
  is itself.

The head is written in one place, `site/templates/base.html`, with the image's type and size read
from the served asset by `get_image_metadata`; the i18n pass (`scripts/lib/site-i18n.mjs`
`shareTags`) is the one step after it, because only it knows the copies: it sets `og:locale`,
`og:locale:alternate`, `og:url` from the canonical, and `twitter:title` and
`twitter:description` from the finished Open Graph values. `scripts/lib/page-head.mjs` then
finishes every head, as the last step of `scripts/site-build`, because only a finished tree holds
the pages above a page and every other page's title: it shortens titles and descriptions, writes
the JSON-LD and the identity tags, and draws the icons. The text a visitor reads on the page, and
the search index (`/docs/index.json`), keep the full titles and descriptions.

A limit, a type or an icon size is changed in `site/data/page-head.json` and nowhere else; a new
page needs no edit at all.

The photos are written by `scripts/lib/share-cards.mjs`, after the languages and before the heads
are finished, from the scenes of `share/design/brand/scenes`. The people in them are invented and
the photos generated: `scenes.json` keeps the words each was made from, and every alt text says so.
A scene shows no real person, no other company's mark and no text of its own.

# Enforcement

`scripts/lib/share-check.mjs` judges the built tree and prints the derived inventory.
`scripts/site-check` relays it and fails when it exits non-zero, including when it printed no
failure; `scripts/site-check` runs in validate.yml's site-build job and, through
`scripts/pages check`, in pages.yml's deploy job before anything is pushed to gh-pages.
`scripts/lib/share-check.test.mjs` holds the validator to a fixture tree: a valid tree and a new
valid page with its copy pass, and every mutation above is refused with its own finding.
`scripts/lib/page-head.test.mjs` holds the step that writes: its cuts, its type map, its escaping
(no value can end the script element) and its second run, which writes the same bytes.
`test/cases/4864_every_page_carries_its_share_contract.sh` runs those tests and holds
site-check to relaying the validator and to failing on its silent exit.

# Not covered

Whether a platform renders the preview as intended is the platform's: local checks prove the
head and the asset, not X's, LinkedIn's or Facebook's crop or cache. `twitter:site` and
`fb:app_id` are not owed: the site declares no account to name. The foreign mounts (I4872) are
their own issue.
