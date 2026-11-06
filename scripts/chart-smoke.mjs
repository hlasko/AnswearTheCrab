// Real browser acceptance for the compiled application. No provider requests.
// Run only against a disposable atp_chart_* database and its isolated server.
import { chromium, webkit } from 'playwright';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdir, mkdtemp, readFile, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { createDiagnosticBuffer } from './chart-diagnostics.mjs';

// Never dump the environment, request headers, cookies, or response bodies.
const secrets = Object.entries(process.env)
  .filter(([key, value]) => /secret|token|password|api_?key|credential|database_url/i.test(key) && value?.length >= 4)
  .map(([, value]) => value);
const redact = value => {
  let text = String(value);
  for (const secret of secrets) text = text.split(secret).join('[REDACTED]');
  return text.replace(/(\b[a-z][a-z0-9+.-]*:\/\/)[^\s/@]+:[^\s/@]+@/gi, '$1[REDACTED]@')
    .replace(/([?&](?:token|key|api_key|secret|password|access_token)=)[^&#\s"'<>]*/gi, '$1[REDACTED]')
    .replace(/(\b(?:authorization|password|secret|api[_-]?key|access[_-]?token)\b["']?\s*[:=]\s*["']?)[^\s,"'<>]+/gi, '$1[REDACTED]')
    .replace(/\bBearer\s+[\w.+/=-]+/gi, 'Bearer [REDACTED]');
};
const bounded = async operation => {
  let timer;
  try {
    return await Promise.race([
      Promise.resolve().then(operation),
      new Promise((_, reject) => { timer = setTimeout(() => reject(new Error('Diagnostic timed out')), 5000); }),
    ]);
  } finally { clearTimeout(timer); }
};

const base = process.env.ATP_CHART_BASE_URL || 'http://127.0.0.1:3018';
const db = process.env.ATP_CHART_TEST_DATABASE_URL;
if (process.env.ATP_SMOKE_ALLOW_FIXTURES !== '1' || !db || !/^postgresql:\/\/\/atp_chart_[a-z0-9_]+$/.test(db)) {
  throw new Error('Use ATP_SMOKE_ALLOW_FIXTURES=1 and a disposable postgresql:///atp_chart_* database.');
}
const sql = text => execFileSync('psql', [db, '-X', '-v', 'ON_ERROR_STOP=1', '-c', text], { encoding: 'utf8' });
const done = '44444444-4444-4444-8444-444444444444';
const pending = '55555555-5555-4555-8555-555555555555';
const empty = '66666666-6666-4666-8666-666666666666';
const categories = '77777777-7777-4777-8777-777777777777';
sql(`
  insert into searches(id, keyword, language, country, source, status, suggestion_count) values
  ('${done}', 'Chart test coffee', 'en', 'us', 'google', 'done', 145),
  ('${pending}', 'Chart test polling', 'en', 'us', 'google', 'pending', 0),
  ('${empty}', 'Chart test empty', 'en', 'us', 'google', 'done', 0),
  ('${categories}', 'Chart test Polish tables', 'pl', 'pl', 'google', 'done', 7)
  on conflict(id) do update set status=excluded.status;
  delete from suggestions where search_id in ('${done}', '${pending}', '${empty}', '${categories}');
  insert into suggestions(search_id,text,category,modifier,search_volume,cpc)
  select '${done}', 'coffee question ' || g || ' phrase ' || n, 'questions', 'group ' || g, n*100, 1.25
  from generate_series(1,12) g cross join generate_series(1,12) n
  on conflict do nothing;
  update suggestions set cpc=0, bing_volume=0, competition=0
    where search_id='${done}' and text='coffee question 1 phrase 12';
  insert into suggestions(search_id,text,category,modifier) values
    ('${done}', 'coffee for breakfast', 'prepositions', 'for'),
    ('${categories}', 'czy kawa jest zdrowa', 'questions', 'czy'),
    ('${categories}', 'co daje kawa', 'questions', 'co'),
    ('${categories}', 'jak parzyć kawę <b>bez cukru</b>', 'questions', 'jak'),
    ('${categories}', 'kawa dla początkujących', 'prepositions', 'dla'),
    ('${categories}', 'kawa czy herbata', 'comparisons', 'czy'),
    ('${categories}', 'kawa aromatyczna', 'alphabetical', 'a'),
    ('${categories}', 'kawa ' || repeat('bardzo długa fraza ', 20), 'related', 'related');
`);
const engine = process.env.ATP_CHART_BROWSER === 'webkit' ? webkit : chromium;
const browser = await engine.launch({ headless: true });
let failed = false;
let page;
const { entries: diagnostics, record } = createDiagnosticBuffer();
const diagnosticTasks = new Set();
const diagnosticError = error => record({ type: 'diagnostic-error', message: redact(error?.message || error) });
const saveFailure = async error => {
  const output = process.env.ATP_CHART_ARTIFACT_DIR || process.env.JCODE_SCRATCH_DIR;
  record({ type: 'failure', message: redact(error?.stack || error) });
  await bounded(() => Promise.all([...diagnosticTasks])).catch(diagnosticError);
  if (!output) {
    console.error('FAILURE DIAGNOSTICS', JSON.stringify(diagnostics));
    return;
  }
  await bounded(() => mkdir(output, { recursive: true }));
  const directory = await bounded(() => mkdtemp(join(output, 'chart-smoke-failure-')));
  const attempt = async operation => { try { await bounded(operation); } catch (error) { diagnosticError(error); } };
  if (page) {
    // Clone rather than mutate the app. Omit executable/embedded state and form values.
    await attempt(async () => {
      const html = await page.evaluate(() => {
        const root = document.documentElement.cloneNode(true);
        root.querySelectorAll('script, input[type="hidden"], [data-secret], [data-token]').forEach(node => node.remove());
        root.querySelectorAll('input, textarea, select').forEach(node => {
          node.removeAttribute('value');
          node.textContent = '[REDACTED]';
        });
        root.querySelectorAll('*').forEach(node => {
          for (const attribute of [...node.attributes]) {
            if (/secret|token|password|api.?key|authorization|^on/i.test(attribute.name)) node.removeAttribute(attribute.name);
          }
        });
        return '<!DOCTYPE html>\n' + root.outerHTML;
      });
      await writeFile(join(directory, 'page.html'), redact(html), { mode: 0o600 });
    });
    await attempt(() => page.screenshot({
      path: join(directory, 'page.png'), fullPage: true, timeout: 4000,
      mask: [page.locator('input, textarea, select, [data-secret], [data-token]')],
    }));
  }
  await bounded(() => writeFile(join(directory, 'console.json'), JSON.stringify(diagnostics, null, 2), { mode: 0o600 }));
  console.error('Failure artifacts saved:', redact(directory));
};
try {
const context = await browser.newContext({ viewport: { width: 1280, height: 900 } });
// Chromium's default ten frames stop inside Rust's panic machinery, before
// the application component that caused a hydration mismatch. Test-only.
await context.addInitScript(() => { Error.stackTraceLimit = 100; });
page = await context.newPage();
page.setDefaultTimeout(15000);
const errors = [];
const httpChecks = [];
page.on('pageerror', e => {
  errors.push(e.message);
  record({ type: 'pageerror', message: redact(e.stack || e.message) });
  console.error('BROWSER ERROR', redact(e.stack));
});
page.on('console', message => {
  if (['error', 'warning'].includes(message.type())) console.error('BROWSER CONSOLE', redact(message.text()));
  const entry = { type: message.type(), text: redact(message.text()), arguments: [] };
  if (!record(entry)) return;
  // Ordinary log floods must not consume all DOM-argument capture work.
  if (!['error', 'warning'].includes(message.type())) return;
  // EventEmitter does not await listeners. Attach rejection handlers immediately.
  const task = bounded(async () => {
    entry.arguments = await Promise.all(message.args().slice(0, 20).map(async argument => {
      try {
        const value = await argument.evaluate(value => {
          if (typeof Node !== 'undefined' && value instanceof Node) {
            const clone = value.cloneNode(true);
            const nodes = [clone, ...(clone.querySelectorAll?.('*') || [])];
            for (const node of nodes) {
              if (node.matches?.('script, input, textarea, select, [data-secret], [data-token]')) {
                node.textContent = '[REDACTED]';
                node.removeAttribute('value');
              }
              for (const attribute of [...(node.attributes || [])]) {
                if (/secret|token|password|api.?key|authorization|^on/i.test(attribute.name)) node.removeAttribute(attribute.name);
              }
            }
            return { outerHTML: clone.outerHTML, nodeType: clone.nodeType, textContent: clone.textContent };
          }
          if (value instanceof Error) return { name: value.name, message: value.message, stack: value.stack };
          return value;
        });
        return redact(JSON.stringify(value) ?? String(value)).slice(0, 16000);
      } catch (error) { return { unavailable: redact(error.message) }; }
    }));
  }).catch(diagnosticError);
  diagnosticTasks.add(task);
  void task.then(() => diagnosticTasks.delete(task)).catch(diagnosticError);
});
page.on('response', response => {
  if (response.status() >= 400) httpChecks.push(response.text().then(body => {
    // The app auto-requests optional AI summaries. Paid providers are disabled
    // in this installation. No other failed request is accepted.
    assert.match(response.url(), /\/api\/summarise_section/);
    assert.equal(response.status(), 500);
    assert.equal(body, 'ServerError|summaries need OPENROUTER_API_KEY');
  }).then(() => null, error => {
    record({ type: 'http-error', status: response.status(), message: redact(error.message) });
    return error;
  }));
});
const showSidebar = async () => {
  const toggle = page.locator('#sidebar-menu-toggle');
  if (await toggle.isVisible() && await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
};
const chooseTab = async name => {
  await showSidebar();
  await page.getByRole('tab', { name }).click();
};
const ready = async () => {
  await page.waitForFunction(() => {
    const stages = [...document.querySelectorAll('.wheel-stage')].filter(s => s.getClientRects().length > 0);
    return stages.length === 1 && stages.every(s => s.getAttribute('aria-busy') === 'false'
      && s.querySelector('.chart-ready') && s.querySelector('.chart-loading').hidden
      && s.querySelector('.chart-error').hidden);
  });
  const charts = await page.locator('.wheel:visible .wheel-svg').evaluateAll(elements => elements.map(svg => ({
    namespaces: [...new Set([svg, ...svg.querySelectorAll('*')].map(n => n.namespaceURI))],
    spokes: svg.querySelectorAll('.spoke').length,
    painted: [...svg.querySelectorAll('.spoke')].every(n => n.getBBox().width > 0 && n.getBBox().height > 0),
    visible: getComputedStyle(svg).visibility,
  })));
  assert.ok(charts.every(c => c.spokes > 0 && c.painted && c.visible === 'visible'));
  assert.ok(charts.every(c => c.namespaces.length === 1 && c.namespaces[0] === 'http://www.w3.org/2000/svg'));
  assert.equal(await page.locator('.wheel:visible .png:disabled').count(), 0);
  assert.equal(await page.locator('.wheel:visible').count(), 1);
  assert.equal(await page.getByRole('tab', { selected: true, includeHidden: true }).count(), 1);
  assert.equal(await page.locator('.wheel-table:visible').count(), 1);
  return charts;
};
  // Slow initial hydration: spinner is real, chart hidden, export disabled.
  let release;
  const gate = new Promise(resolve => { release = resolve; });
  await page.route('**/*.wasm*', async route => { await gate; await route.continue(); });
  await page.goto(`${base}/search/${done}`, { waitUntil: 'domcontentloaded' });
  await page.locator('.wheel-stage .chart-loading').first().waitFor({ state: 'visible' });
  assert.equal(await page.locator('.wheel-content').first().evaluate(e => getComputedStyle(e).visibility), 'hidden');
  assert.ok(await page.locator('.wheel .png').first().isDisabled());
  assert.equal(await page.locator('.wheel-stage').first().getAttribute('aria-busy'), 'true');
  assert.equal(await page.locator('.wheel').count(), 2);
  assert.equal(await page.locator('.wheel:visible').count(), 1, 'SSR exposes only the initial category before hydration');
  release();
  await ready();
  assert.equal(await page.getByRole('tab', { selected: true, includeHidden: true }).getAttribute('aria-controls'), 'cat-questions');
  await page.unrouteAll({ behavior: 'wait' });
  console.log('PASS cold SSR: loading -> hydrated SVG -> enabled PNG');

  // Navigate via the actual router, retaining a window marker to exclude reload.
  await page.getByRole('link', { name: 'Research', exact: true }).click();
  const link = page.locator(`.recent-list a[href="/search/${done}"]`).first();
  await link.waitFor();
  await page.evaluate(() => { window.chartNavigationMarker = 'retained'; });
  await link.click();
  const spaCharts = await ready();
  assert.equal(await page.evaluate(() => window.chartNavigationMarker), 'retained');
  console.log('PASS first SPA navigation: SVG-only nodes with nonzero graphics bounds', JSON.stringify(spaCharts));

  // The wheel's underlying phrases are readable and selectable below the chart.
  const table = page.locator('.wheel-table').first();
  await table.waitFor({ state: 'visible' });
  assert.equal(await table.locator('tbody input.pick').count(), 144);
  assert.equal(await table.locator('tbody input.pick:visible').count(), 72);
  assert.deepEqual(await table.locator('thead th').allTextContents(),
    ['Select', 'Group', 'Keyword phrase', 'Google / month', 'Bing / month', 'CPC (USD)', 'Paid competition (0–100)']);
  const zeroRow = table.locator('tr').filter({ has: page.locator('input.pick[value="coffee question 1 phrase 12"]') });
  assert.deepEqual((await zeroRow.locator('td').allTextContents()).slice(1),
    ['group 1', 'coffee question 1 phrase 12', '1200', '0', '$0.00', '0']);
  const unknownRow = table.locator('tr').filter({ has: page.locator('input.pick[value="coffee question 1 phrase 11"]') });
  assert.deepEqual((await unknownRow.locator('td').allTextContents()).slice(1),
    ['group 1', 'coffee question 1 phrase 11', '1100', 'Unknown', '$1.25', 'Unknown']);
  const chartBox = await page.locator('.wheel-chart').first().boundingBox();
  const tableBox = await table.boundingBox();
  assert.ok(tableBox.y >= chartBox.y + chartBox.height - 1, 'Table must be below the wheel on desktop');
  const firstPick = table.locator('input.pick:visible').first();
  const phrase = await firstPick.inputValue();
  assert.ok((await firstPick.getAttribute('aria-label'))?.includes(phrase));
  assert.ok((await firstPick.locator('xpath=ancestor::tr').innerText()).includes(phrase));
  await firstPick.check();
  await page.getByRole('button', { name: 'Create 1 brief', exact: true }).waitFor();
  await page.locator('.wheel .expand').first().click();
  assert.equal(await table.locator('input.pick:visible').count(), 144);
  const lastPick = table.locator('input.pick').last();
  await lastPick.check();
  await page.getByRole('button', { name: 'Create 2 briefs', exact: true }).waitFor();
  await chooseTab(/^Prepositions/);
  await ready();
  assert.equal(await table.locator('input.pick:visible').count(), 0);
  await chooseTab(/^Questions/);
  await ready();
  assert.equal(await table.locator('input.pick:visible').count(), 144, 'Expanded state survives category switch');
  assert.equal(await table.locator('input.pick:checked').count(), 2);
  await page.locator('.wheel .expand').first().click();
  assert.equal(await table.locator('input.pick:visible').count(), 72);
  assert.equal(await table.locator('input.pick:checked').count(), 2);
  await page.locator('.wheel .expand').first().click();
  assert.ok(await lastPick.isChecked(), 'Expanding again retains hidden selections');
  await lastPick.uncheck();
  await firstPick.uncheck();
  await page.getByRole('button', { name: 'Create briefs', exact: true }).waitFor();
  await page.locator('.wheel .expand').first().click();
  console.log('PASS data table: 144 phrases, preview, below-chart layout, accessible checkboxes, brief count, selection retention');

  const downloadEvent = page.waitForEvent('download');
  void downloadEvent.catch(() => {});
  await page.locator('.wheel .png').first().click();
  const download = await downloadEvent;
  const bytes = await readFile(await download.path());
  assert.equal(bytes.subarray(0, 8).toString('hex'), '89504e470d0a1a0a');
  assert.ok(bytes.length > 1000);
  console.log('PASS first-navigation PNG export', bytes.length, 'bytes');

  // Failure is explicit and retry actually remounts, rather than spinning forever.
  await page.getByRole('link', { name: 'Research', exact: true }).click();
  await link.waitFor();
  await page.evaluate(() => {
    const observer = new MutationObserver(() => {
      const svg = document.querySelector('.wheel-content svg');
      if (svg) { observer.disconnect(); svg.append(document.createElement('a')); }
    });
    observer.observe(document.body, { childList: true, subtree: true });
  });
  await link.click();
  await page.locator('.chart-error').first().waitFor({ state: 'visible' });
  assert.equal(await page.locator('.wheel-stage').first().getAttribute('aria-busy'), 'false');
  assert.ok(await page.locator('.wheel .png').first().isDisabled());
  await page.getByRole('button', { name: 'Retry chart', exact: true }).first().click();
  await ready();
  console.log('PASS injected DOM failure: finite error state -> retry remount -> ready');

  await page.getByRole('link', { name: 'Research', exact: true }).click();
  await page.locator(`.recent-list a[href="/search/${pending}"]`).first().click();
  await page.waitForFunction(() => document.querySelector('main')?.textContent.includes('Chart test polling'));
  assert.equal(await page.locator('.wheel-svg').count(), 0);
  sql(`insert into suggestions(search_id,text,category,modifier,search_volume)
       values ('${pending}','how to brew coffee','questions','how',100) on conflict do nothing;
       update searches set status='done', suggestion_count=1 where id='${pending}';`);
  await ready();
  assert.equal(await page.evaluate(() => window.chartNavigationMarker), 'retained');
  console.log('PASS pending -> done polling: chart appears without reload');

  await page.setViewportSize({ width: 390, height: 844 });
  await ready();
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1));
  const mobileTable = page.locator('.wheel-table').first();
  assert.equal(await mobileTable.locator('tbody input.pick').count(), 1);
  assert.deepEqual(await mobileTable.locator('thead th').allTextContents(),
    ['Select', 'Group', 'Keyword phrase', 'Google / month']);
  assert.ok(await page.locator('.wheel-table-scroll').first().evaluate(el => el.scrollWidth > el.clientWidth));
  const mobileRow = mobileTable.locator('tbody tr').filter({ has: page.locator('input.pick') }).first();
  assert.match(await mobileRow.innerText(), /how to brew coffee/);
  assert.match(await mobileRow.innerText(), /100/);
  const mobilePick = mobileTable.locator('input.pick').first();
  await mobilePick.focus();
  await page.keyboard.press('Space');
  assert.ok(await mobilePick.isChecked());
  await page.getByRole('button', { name: 'Create 1 brief', exact: true }).waitFor();
  await page.keyboard.press('Space');
  assert.equal(await mobilePick.isChecked(), false);
  const mobileChartBox = await page.locator('.wheel-chart').first().boundingBox();
  const mobileTableBox = await mobileTable.boundingBox();
  assert.ok(mobileTableBox.y >= mobileChartBox.y + mobileChartBox.height - 1);
  console.log('PASS mobile data table: polling row, volume, keyboard selection, below-chart layout, no page overflow');
  await page.emulateMedia({ reducedMotion: 'reduce' });
  assert.equal(await page.locator('.chart-loading .spinner').first().evaluate(e => getComputedStyle(e).animationName), 'none');
  const output = process.env.JCODE_SCRATCH_DIR;
  if (output) { await mkdir(output, { recursive: true }); await page.locator('.wheel').first().screenshot({ path: `${output}/chart-loading-fixed-mobile.png` }); }
  await page.goto(`${base}/search/${categories}`, { waitUntil: 'networkidle' });
  await ready();
  assert.equal(await page.locator('.wheel-table').count(), 5);
  assert.equal(new Set(await page.locator('.wheel-table').evaluateAll(tables => tables.map(t => t.id))).size, 5);
  for (const categoryTable of await page.locator('.wheel-table').all()) {
    assert.deepEqual(await categoryTable.locator('thead th').allTextContents(), ['Select', 'Group', 'Keyword phrase']);
    assert.equal(await categoryTable.locator('thead th[scope="col"]').count(), 3);
  }
  assert.deepEqual((await page.locator('#cat-questions .group-cell').allTextContents()).sort(), ['co', 'czy', 'jak']);
  assert.equal(await page.locator('.wheel-table .phrase-cell b').count(), 0);
  const literalPhrase = 'jak parzyć kawę <b>bez cukru</b>';
  const literalLink = page.locator('.wheel-table').getByRole('link', { name: literalPhrase, exact: true });
  assert.equal(new URL(await literalLink.getAttribute('href')).searchParams.get('q'), literalPhrase);
  for (const width of [320, 390, 768, 1280]) {
    await page.setViewportSize({ width, height: 900 });
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), `Page overflow at ${width}`);
    for (const tab of await page.locator('[role="tab"]').all()) {
      await showSidebar();
      await tab.click();
      await ready();
      const panelId = await tab.getAttribute('aria-controls');
      const wheel = page.locator(`[id="${panelId}"]`);
      assert.equal(await wheel.getAttribute('role'), 'tabpanel');
      assert.equal(await wheel.getAttribute('aria-labelledby'), await tab.getAttribute('id'));
      const chart = await wheel.locator('.wheel-chart').boundingBox();
      const data = await wheel.locator('.wheel-table').boundingBox();
      assert.ok(data.y >= chart.y + chart.height - 1, `Table not below chart at ${width}`);
    }
  }
  const selectedPhrases = ['czy kawa jest zdrowa', 'kawa dla początkujących'];
  for (const [index, text] of selectedPhrases.entries()) {
    await chooseTab(index === 0 ? /^Questions/ : /^Prepositions/);
    await ready();
    await page.getByRole('checkbox', { name: `Select ${text} for a content brief`, exact: true }).check();
  }
  await chooseTab(/^Questions/);
  await ready();
  assert.ok(await page.getByRole('checkbox', { name: `Select ${selectedPhrases[0]} for a content brief`, exact: true }).isChecked());
  await page.getByRole('button', { name: 'Create 2 briefs', exact: true }).waitFor();
  // Exercise the real click collector and native form data without enqueuing paid work.
  await page.locator('#brief-form').evaluate(form => {
    form.addEventListener('submit', event => {
      event.preventDefault();
      event.stopImmediatePropagation();
      window.chartBriefForm = Object.fromEntries(new FormData(form));
    }, { capture: true, once: true });
  });
  await page.getByRole('button', { name: 'Create 2 briefs', exact: true }).click();
  const submitted = await page.evaluate(() => window.chartBriefForm);
  assert.equal(submitted.search_id, categories);
  assert.deepEqual(submitted.topics.split('\n').sort(), selectedPhrases.slice().sort());
  console.log('PASS all five categories: Polish groups, no metrics, escaped phrases, four viewport sizes, cross-table selection and real form payload');

  const tabs = page.locator('[role="tab"]');
  await showSidebar();
  await tabs.first().focus();
  await page.keyboard.press('ArrowRight');
  await ready();
  assert.equal(await tabs.nth(1).getAttribute('aria-selected'), 'true');
  assert.ok(await tabs.nth(1).evaluate(el => el === document.activeElement));
  await page.keyboard.press('End');
  await ready();
  assert.equal(await tabs.last().getAttribute('aria-selected'), 'true');
  await page.keyboard.press('ArrowRight');
  await ready();
  assert.equal(await tabs.first().getAttribute('aria-selected'), 'true');
  await page.keyboard.press('ArrowLeft');
  await ready();
  assert.equal(await tabs.last().getAttribute('aria-selected'), 'true');
  await page.keyboard.press('Home');
  await ready();
  assert.equal(await tabs.first().getAttribute('aria-selected'), 'true');
  assert.equal(await page.locator('[role="tab"][tabindex="0"]').count(), 1);
  await page.evaluate(async () => {
    const buttons = [...document.querySelectorAll('[role="tab"]')];
    for (let n = 0; n < 30; n++) {
      buttons[n % buttons.length].click();
      if (n % 2) await new Promise(requestAnimationFrame);
    }
    buttons[2].click();
  });
  await ready();
  assert.equal(await page.locator('.wheel:visible').getAttribute('id'), 'cat-comparisons');
  assert.equal(await page.locator('.chart-error:not([hidden])').count(), 0);
  const switchedDownloadEvent = page.waitForEvent('download');
  void switchedDownloadEvent.catch(() => {});
  await page.locator('.wheel:visible .png').click();
  const switchedDownload = await switchedDownloadEvent;
  assert.equal(switchedDownload.suggestedFilename(), 'comparisons.png');
  const switchedBytes = await readFile(await switchedDownload.path());
  assert.equal(switchedBytes.subarray(0, 8).toString('hex'), '89504e470d0a1a0a');
  await page.getByRole('link', { name: 'Phrases & trends', exact: true }).click();
  assert.equal(new URL(page.url()).hash, '#intent');
  assert.equal(await page.locator('.wheel:visible').getAttribute('id'), 'cat-comparisons');
  const filter = page.getByRole('searchbox', { name: 'Filter suggestions', exact: true });
  await filter.fill('aromatyczna');
  await ready();
  assert.equal(await tabs.count(), 1);
  assert.equal(await page.locator('.wheel:visible').getAttribute('id'), 'cat-alphabeticals');
  await filter.fill('no-matching-phrase-918273');
  await page.getByText('No suggestions match that filter.', { exact: true }).waitFor();
  assert.equal(await tabs.count(), 0);
  assert.equal(await page.locator('.wheel:visible').count(), 0);
  await filter.fill('');
  await ready();
  assert.equal(await tabs.count(), 5);
  assert.equal(await page.locator('.wheel:visible').getAttribute('id'), 'cat-questions');
  console.log('PASS category tabs: SSR single panel, state retention, keyboard focus/wrap, rapid switching, active PNG, other section links, filter fallback');
  await page.goto(`${base}/search/${empty}`, { waitUntil: 'networkidle' });
  assert.equal(await page.locator('.wheel-stage').count(), 0);
  assert.equal(await page.getByRole('tab').count(), 0);
  assert.equal(await page.locator('.chart-loading:visible').count(), 0);
  const httpFailures = (await Promise.all(httpChecks)).filter(Boolean);
  if (httpFailures.length) throw httpFailures[0];
  assert.deepEqual(errors, []);
  console.log('PASS mobile, reduced motion, empty results, no hydration exceptions');

} catch (error) {
  failed = true;
  try { await saveFailure(error); }
  catch (diagnosticFailure) { console.error('Failure diagnostics unavailable:', redact(diagnosticFailure?.message || diagnosticFailure)); }
  throw error;
} finally {
  try { await browser.close(); }
  catch (error) {
    if (!failed) throw error;
    console.error('Browser cleanup failed:', redact(error?.message || error));
  }
}
