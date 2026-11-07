# Radar search history

## Requested behavior

Save Radar searches in PostgreSQL and reopen them later. Each successful search, including an empty result, stores normalized filters and an immutable result snapshot. Opening history reads that snapshot, not the current corpus. An explicit rerun searches current local records and creates a new history entry.

The existing Radar scope remains unchanged: it examines locally recorded answers, not the live web. No paid provider call or job is needed to save or reopen a Radar search. History belongs to the app's shared database, consistent with the existing single-workspace app. Earlier searches cannot be reconstructed retroactively because they were not stored.

## Acceptance command

```sh
LEPTOS_SITE_ROOT=target/radar-test-site cargo leptos build
npm --prefix scripts run test:radar-history
```

Set `JCODE_SCRATCH_DIR` to an absolute scratch directory. The command creates its own database, starts the real app on a free loopback port with provider credentials disabled, uses Chromium and WebKit, writes artifacts and removes its own database afterward. `ATP_KEEP_TEST_DATABASE=1` keeps that test database for diagnosis.

The browser workflow saves a search, changes the underlying answer fixture, reloads the app, opens history, verifies the original answer and restored filters, reruns against changed data, and reopens the older snapshot. It also checks mobile overflow and hydration exceptions. It must never reset or seed the user's database.

## Verified behavior

- `cargo test --no-default-features --features ssr --test radar --test radar_history --test migrations -- --include-ignored`: seven tests passed, including real PostgreSQL roundtrip, immutable-update rejection, 103-entry pagination, invalid/missing IDs and startup migration registration.
- Real-app browser acceptance passed in Chromium and WebKit after the form-readiness fix.

| Requirement | Observed acceptance |
| --- | --- |
| Automatic persistent save | Submitting the actual Radar form inserts a PostgreSQL row, including normalized domain and engine/country/language/subdomain filters. |
| Reopen after reload | History survives page reload; Open saved result restores the filters and the saved answer. The selected result has a `/radar?saved=UUID` URL. |
| Historical result remains historical | The test changes the source answer, then reloads and opens the older result. It still contains the original answer and creates no additional row. |
| Rerun | Run again sees the changed answer and inserts a separate row. The earlier result is still accessible and unchanged. |
| Empty and invalid searches | A valid search with no matches is saved. An invalid domain and invalid/missing saved IDs show errors without creating history. |
| Older history | The browser seeds more than one page in its disposable DB, visits Older searches, finds the original entry, and returns through Newer searches without duplicate page IDs. |
| Mobile and hydration | 390px layout has no horizontal overflow and both engines report no page exceptions. |

Acceptance exposed a pre-hydration input race: controlled form values could clear text entered before the client was ready. Radar controls now remain disabled until hydration is ready, and the complete browser workflow passed without adding a test sleep. Saved links and history require JavaScript, like the rest of the interactive app.

## Local delivery

Built the standard `target/site` bundle and restarted the existing app instances on ports 2999 and 3002 with `run.sh --no-build --kill`, applying the additive migration at startup. Read-only checks against both live instances passed in Chromium and WebKit: history loaded from the actual database, the form became enabled after hydration, sidebar rendered and no page errors occurred. No test searches were inserted into the user's database. Final test screenshots in scratch `radar-history-8HxEz1` were inspected on desktop and mobile. No git push was performed.

## Additional live instance correction

A later user report exposed another repository-root app process on port **2998**, started before the history feature. It shared the updated `target/site` client assets but its running server binary had no history endpoint. The exact `POST /api/list_radar_history11243081513878115431` returned `404 text/html` with the app's Page not found document, reproducing the reported deserialization error. The same request on 2999 and 3002 returned JSON.

Restarted only the confirmed stale app on 2998, preserving its address and database. The exact POST now returns `200 application/json` on all three ports. Chromium and WebKit passed live history load and Refresh history on each port. A separate browser replayed the captured pre-fix HTML response and recovered by clicking Refresh history without reloading the page. The scratch test server on 3018 was identified by its working directory and left untouched. No search rows were added during these checks.

Before future client-bundle changes, enumerate **all** `atp` listening processes with their ports and working directories, rather than assuming the last two known ports are the full deployment. Repository-root processes sharing `target/site` must use a matching server binary. A test instance with its own asset root is not the user's live app.
