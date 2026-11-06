# Wheel phrase tables, 2026-11-06

## Request and interpretation

The user requested dataframes under wheel charts for groups such as Polish `czy`, `co`, and other modifiers, with a checker. Implemented this as semantic data tables with a checkbox per phrase, using the existing content-brief selection contract. Group values come from actual suggestion modifiers, not a hard-coded vocabulary. This is not a spreadsheet editor or a new fact-checking service.

## Behavior

Every category now places its table below the chart and chart facts, on desktop and mobile. Columns are Select, Group, Keyword phrase, plus category-populated Google/month, Bing/month, CPC USD and paid competition (0–100). Missing values within an available column say Unknown. Known zero values remain zero. Entirely unavailable metric columns are omitted. Links continue opening the phrase in Google.

The existing six-phrases-per-modifier preview remains. Show all/Show less hides rows without unmounting them, preserving selection. A caption states the displayed count, the expansion button exposes aria-expanded/aria-controls, and checkboxes identify the phrase. Input class/value and bubbling change events remain compatible with BriefBar. A focusable horizontal scrolling region contains wide tables without widening the mobile page.

## Requirement-to-observation map

Real compiled Leptos SSR/WASM was tested on an isolated server at port 3021 with a fresh disposable `atp_chart_tables_20261106_1647` database and paid provider credentials disabled. Both Chromium and WebKit passed the checked-in `scripts/chart-smoke.mjs` workflow.

| Requirement | Observed acceptance |
| --- | --- |
| Table underneath chart | Bounding boxes confirmed table below chart on 1280px desktop and 390px mobile, including one-group and twelve-group categories. |
| Underlying phrase data and groups | All 144 fixture phrases were present. Exact Group, Phrase and metric cell values matched database fixtures. |
| Metric availability and accuracy | All seven headings appeared for populated metrics. Bing=0, CPC=$0.00, competition=0 remained zero; missing metrics showed Unknown. Polling fixture omitted all unsupported columns. |
| Checkboxes | Selecting rows updated the actual Create briefs button to 1 and 2, and deselection restored its empty state. Accessible names included phrase text. Mobile keyboard Space toggled selection. |
| Preview/full data and selection retention | 72 preview rows became 144 with Show all. Two checked rows remained checked across collapse and expansion, including a hidden row. |
| Mobile layout | Document width did not exceed viewport; the table's own scrolling region had overflow. A mobile screenshot was inspected. |
| Existing chart behavior | Delayed WASM spinner, first SPA navigation without reload, correct SVG namespaces/painted spokes, real PNG downloads, injected chart error/retry, pending-to-done polling, reduced motion and empty results all passed. |

Build checks: default SSR cargo check, hydrate-target cargo check, cargo leptos build with a separate site-root, node syntax and six diagnostic-buffer unit tests passed. No new packages.

The browser tests verify the existing brief selection UI integration, not paid brief generation. Expected optional-summary API 500 responses were accepted only for the exact missing OPENROUTER_API_KEY error, as before. The historical intermittent hydration issue remains unclaimed. The user's existing app servers, including port 2999, were not restarted or deployed. The owned test server was stopped after acceptance.

## Additional category and responsive validation

The checked-in smoke now also loads all five wheel categories together, with actual Polish modifiers `czy`, `co`, `jak`, absent metrics, literal HTML-like phrase text and a long phrase. Both Chromium and WebKit passed: distinct table IDs, correct groups, only the three base columns when no metrics exist, literal text escaping and encoded search links. At 320, 390, 768 and 1280px every table remained below its chart and the document stayed within the viewport.

Selecting phrases from two different tables updated Create 2 briefs. Clicking that real button produced native form data containing the exact two phrases and the correct search ID. A capture-phase submit listener prevented submission before the server action, so no paid brief job was created. This tests the real client collector, not paid backend generation.

This stronger test initially found three existing page-level overflow sources outside the new wheel tables: the unwrapped Phrases & trends table at 320px (document width395), header navigation at 768px (width784), and WebKit's filter input minimum width at 320px (width326). Added an accessible horizontal scroll wrapper around the existing table, moved only header wrapping to the 960px breakpoint, and allowed the filter input to shrink. The complete smoke passed again in both engines after rebuilding final SSR/WASM and CSS, including all earlier chart and selection assertions. No failure assertions were removed or weakened.

## Repeatable browser test

Against a matching disposable database and running server built from this revision:

```sh
ATP_SMOKE_ALLOW_FIXTURES=1 \
ATP_CHART_TEST_DATABASE_URL=postgresql:///atp_chart_YOUR_DISPOSABLE_DATABASE \
ATP_CHART_BASE_URL=http://127.0.0.1:YOUR_TEST_PORT \
ATP_CHART_BROWSER=chromium \
npm --prefix scripts run test:chart-smoke
```

Use a lowercase database name matching the script guard, and repeat with ATP_CHART_BROWSER=webkit. Do not run both simultaneously against the same database because the smoke fixture is mutated.
