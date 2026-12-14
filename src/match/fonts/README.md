# Viewer typefaces

`Outfit-subset.ttf` and `Manrope-subset.ttf` are the faces every label in the
match viewer is drawn with — the name plates over the players, the clock, the
chips, the loading notice.

## Why they are vendored

The viewer rasterizes shirt printing and overlays directly from embedded font
data. Bundling the subsets keeps player names legible across languages on
both the page and the rendering worker.

## Why two of them

These are the same two faces the web UI already ships. `style.css` declares both
under `font-family: "Outfit"`: Outfit for the Latin ranges, Manrope for
`U+0400-045F`, because Outfit has no Cyrillic. The viewer checks the font's
actual coverage in `coverage.rs`. Shirt names are fitted as a unit and
use Manrope if any character falls outside the Outfit subset.

## Provenance

| | Outfit | Manrope |
|---|---|---|
| Upstream | `google/fonts` `ofl/outfit/Outfit[wght].ttf` | `google/fonts` `ofl/manrope/Manrope[wght].ttf` |
| Licence | OFL 1.1 (`OFL-Outfit.txt`), no Reserved Font Name | OFL 1.1 (`OFL-Manrope.txt`), no Reserved Font Name |
| Instance | `wght` 400, which is what `body` renders at | same |
| Size | 111 KB upstream, 49 KB subset | 165 KB upstream, 66 KB subset |

## Known gaps

Two characters in `database.db` are in neither face: `Ə` (U+018F, Azerbaijani
capital schwa, 13 occurrences) and `ӧ` (U+04E7, 1 occurrence). Manrope has the
lowercase `ə`, but no face the web UI ships has the capital, so those names still
show a box. Closing that would mean a third face the rest of the app does not
use.

## Rebuilding

`subset.mjs` documents the ranges and the exact commands, and regenerates
`coverage.rs` alongside the fonts. Rerun it if the database starts shipping a
script the subsets do not cover; the check is that every non-ASCII character in
`database.db` resolves to a glyph in one of the two.
