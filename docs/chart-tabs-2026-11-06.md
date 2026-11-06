# Wheel category tabs, 2026-11-06

## Requested behavior

Category navigation switches the visible wheel instead of scrolling through stacked wheels. Exactly one wheel and its phrase table are displayed. Other section links remain ordinary anchors.

## Implementation

- ResultView renders tab buttons in a labelled tablist. Buttons expose aria-selected, aria-controls and roving tabindex. Arrow keys wrap, Home/End select endpoints and move focus.
- The first available category is selected deterministically during SSR and hydration. Filtering rebuilds the category set and selects its first remaining category; zero matches and empty results have no tabs.
- CategoryBlock panels stay mounted and use hidden plus an explicit CSS rule. Switching does not discard checkbox values or table expansion. Hidden selections still participate in the existing brief form collector.
- Chart readiness runs only for the active category after two animation frames. Each activation/retry has a generation token. Callbacks from a previous activation or disposed navigation cannot report a false zero-size SVG error.
- PNG remains disabled until the active chart is ready. The existing retry behavior is retained.

## Acceptance observations

The checked-in `scripts/chart-smoke.mjs` was updated for the new one-visible-panel contract, while retaining table/metric/PNG/polling/retry assertions. The real compiled SSR/WASM app ran on an owned isolated server at port3021 and a fresh disposable database, with paid providers disabled. Full workflow passed in both Chromium and WebKit.

| Requirement | Concrete observation |
| --- | --- |
| No stacked charts | Before releasing delayed WASM, two mounted categories had exactly one visible panel. Every ready check thereafter required exactly one visible wheel, one visible table and one selected tab. |
| Tabs switch chart and table | Five categories were individually activated at320/390/768/1280px. Each button controlled the matching labelled tabpanel, whose table remained below its chart. |
| Keep selection and expansion | Expanded144-row Questions table with2checked rows survived switching to Prepositions and back. Cross-category selected phrases appeared exactly in native brief form data. Actual submit was stopped before enqueuing paid work. |
| Keyboard and focus | ArrowRight, ArrowLeft wrapping, Home and End selected the expected tab. Focus followed ArrowRight and exactly one tab had tabindex0. |
| Fast switching safety | Thirty rapid switches, including animation-frame-separated changes, ended on Comparisons with a painted ready SVG and no chart error in any panel. |
| Correct export | Export after switching downloaded comparisons.png with a valid PNG signature. Original first-navigation PNG export also passed. |
| Filters and other navigation | Phrases & trends still navigated to #intent without changing the active chart. A filter leaving only Alphabeticals selected it, zero matches removed tabs, clearing restored Questions. |
| Existing functionality | Cold spinner, first SPA navigation without reload, SVG namespaces/painted spokes, error/retry, pending polling, exact metrics including zero/Unknown, mobile keyboard checkboxes, reduced motion and empty results passed. |

Worker cargo checks passed for SSR and wasm hydration. Coordinator reviewed the code diff, built the actual app with cargo leptos, ran full real-browser acceptance and inspected a WebKit desktop screenshot showing the selected Prepositions tab and one panel. The local test server was stopped after use.

No production server was restarted and no push/deployment was performed. The historical intermittent hydration failure is not claimed fixed. Switching tabs preserves selections, but changing the global filter still reconstructs category views as before. Category choice is not persisted across reloads or in URL hashes.
