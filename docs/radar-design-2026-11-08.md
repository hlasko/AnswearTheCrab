# Radar visual integration, 2026-11-08

## Brief

The user supplied the current Radar screenshot and asked to bring its design closer to the rest of the service. This is a presentation improvement, not a change to the local corpus, saved snapshots or matching semantics.

## Design direction

- Existing palette: background `#f2f2f1`, white surfaces `#ffffff`, ink `#1d1d1f`, secondary text `#6b6b70`, separators `#e6e6e5`, coral action `#ff5a3c`.
- Existing Inter/system typography, sentence-case headings, compact metadata. No added fonts, images or libraries.
- Left-align the page beside the navigation rail, including ultrawide displays. Compact search controls above a results-first workspace with a narrower history column to the right. On mobile, results precede history.
- Use real matching-record, prompt and examined-record counts, not reach or invented percentages. Technical qualifications stay available in disclosures, not as paragraphs pushing results off screen.
- Readable UTC timestamps with complete machine-readable `datetime` values. Evidence source links retain their actual destinations.

Baseline on the user's existing saved result: at 1440px the first result started at y=1162px. At 2770px the main content started at x=789px despite a 248px sidebar, and the first result started at y=1142px.

## Acceptance

Run the existing isolated persistence workflow before live delivery:

```sh
LEPTOS_SITE_ROOT=target/radar-test-site cargo leptos build
npm --prefix scripts run test:radar-history
```

Read-only visual acceptance requires a live app with a saved result containing matches:

```sh
ATP_LIVE_BASE_URL=http://127.0.0.1:2998 npm --prefix scripts run test:radar-design
```

Set `JCODE_SCRATCH_DIR` for screenshots. It checks Chromium and WebKit at 1440, 2770, 1024, 768, 390 and 320px, including left alignment, results/history geometry, input sizing, readable timestamps and overflow. Screenshots still require visual inspection.

Inventory all listening `atp` processes before updating assets. At task start the repository-root instances were 2997, 2998, 2999 and 3002. The 3018 scratch server uses a separate working directory and is not a live app target.

## Observed results

- Service styling: inspected actual saved-result screenshots at desktop 1440px and WebKit mobile 390px. Existing sidebar, typography, gray background and coral action now accompany a compact form, flat count strip and structured evidence cards.
- Faster access to evidence: the same saved result begins at y=705px on desktop instead of y=1162px. At 2770px content remains immediately beside the sidebar rather than centered across the entire screen.
- Responsive order: the first visual run exposed a 768px two-column layout. Raised the stacking breakpoint to 1100px, kept results physically before history in the DOM, rebuilt and reran acceptance. All six widths pass on Chromium and WebKit across all four live ports (48 viewport checks), with no horizontal overflow or page exceptions.
- Controls and dates: every tested viewport has consistently sized controls at least 40px high. Visible dates retain complete datetime attributes and no longer display raw microseconds. Three Rust rendering tests pass for DOM order, date formatting, escaped answers, safe source links and retained coverage caveats.
- Persistence: the final complete SSR/WASM browser workflow passes in Chromium and WebKit against disposable databases: automatic save, filter restoration, immutable snapshot after source changes/reload, rerun producing a new snapshot, validation and mobile layout. Artifacts: `radar-history-XCPZlw` under the scratch directory.
- Database boundaries: all seven migration/Radar/history tests pass, including isolated PostgreSQL matching, caps, pagination and snapshot immutability.
- Delivery: rebuilt matching server/client artifacts and restarted confirmed repo-root instances on 2997, 2998, 2999 and 3002. Read-only browser acceptance opened real saved results through each live server. No fixture records were inserted into the user's database. Scratch server 3018 was left untouched.

The visual test requires at least one saved result with matches. Browser evidence verifies layout and preserved behavior, not subjective user approval. Existing build warnings about Leptos metadata `env` and dependency future compatibility remain unrelated to this redesign.
