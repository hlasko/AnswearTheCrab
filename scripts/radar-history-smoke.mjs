// End-to-end persistence acceptance against the real SSR/WASM app and a new DB.
// Build first: LEPTOS_SITE_ROOT=target/radar-test-site cargo leptos build
import { chromium, webkit } from 'playwright';
import { spawn, execFileSync } from 'node:child_process';
import { mkdir, writeFile, mkdtemp } from 'node:fs/promises';
import { resolve, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import net from 'node:net';
import assert from 'node:assert/strict';

const repo = fileURLToPath(new URL('../', import.meta.url));
assert.ok(process.env.JCODE_SCRATCH_DIR, 'Set JCODE_SCRATCH_DIR for isolated server files');
await mkdir(process.env.JCODE_SCRATCH_DIR, { recursive: true });
const output = await mkdtemp(join(process.env.JCODE_SCRATCH_DIR, 'radar-history-'));
const db = `atp_radar_history_${Date.now()}_${process.pid}`;
execFileSync('createdb', [db]);
const sql = text => execFileSync('psql', [`postgresql:///${db}`, '-X', '-v', 'ON_ERROR_STOP=1', '-At', '-c', text], { encoding: 'utf8' }).trim();
const port = await new Promise((resolvePort, reject) => {
  const listener = net.createServer();
  listener.on('error', reject);
  listener.listen(0, '127.0.0.1', () => {
    const { port } = listener.address();
    listener.close(() => resolvePort(port));
  });
});
const base = `http://127.0.0.1:${port}`;
const server = spawn(resolve(repo, 'target/debug/atp'), [], {
  cwd: output,
  env: { PATH: process.env.PATH, HOME: process.env.HOME,
    DATABASE_URL: `postgresql:///${db}`, DATAFORSEO_LOGIN: '', DATAFORSEO_PASSWORD: '', OPENROUTER_API_KEY: '',
    LEPTOS_OUTPUT_NAME: 'atp', LEPTOS_SITE_ROOT: resolve(repo, 'target/radar-test-site'), LEPTOS_SITE_ADDR: `127.0.0.1:${port}` },
  stdio: ['ignore', 'pipe', 'pipe'],
});
let log = '';
server.stdout.on('data', data => { log += data; });
server.stderr.on('data', data => { log += data; });
const closed = new Promise(resolveClose => server.on('close', resolveClose));
try {
  for (let attempt = 0; attempt < 100; attempt++) {
    if (server.exitCode !== null) throw new Error(`Server exited: ${log}`);
    try { if ((await fetch(`${base}/radar`)).ok) break; } catch {}
    if (attempt === 99) throw new Error(`Startup timeout: ${log}`);
    await new Promise(r => setTimeout(r, 200));
  }
  for (const [engine, type] of Object.entries({ chromium, webkit })) {
    const domain = `${engine}-history.example`;
    const runId = engine === 'chromium' ? 'aaaaaaaa-1111-4444-8888-111111111111' : 'aaaaaaaa-1111-4444-8888-222222222222';
    sql(`insert into ai_answer_runs (id, topic, language, country) values ('${runId}', 'History fixture', 'pl', 'pl');
      insert into ai_answers (run_id, question, answer, urls, domains) values ('${runId}', 'History evidence ${engine}', 'Original saved evidence ${domain}', '["https://${domain}/evidence"]', '["${domain}"]');`);
    const browser = await type.launch();
    let page;
    try {
      page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
      const errors = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.goto(`${base}/radar`, { waitUntil: 'domcontentloaded' });
      await page.locator('.radar-form input[name="domain"]').fill(`https://${domain}/path`);
      await page.locator('select[name="engine"]').selectOption('perplexity');
      await page.locator('input[name="country"]').fill('PL');
      await page.locator('input[name="language"]').fill('PL');
      await page.locator('input[name="subdomains"]').check();
      await page.getByRole('button', { name: 'Search local corpus', exact: true }).click();
      const history = page.locator('.radar-history');
      const item = history.locator('.radar-history-item').filter({ hasText: domain }).first();
      await item.waitFor();
      const savedId = await item.getAttribute('data-search-id');
      assert.match(savedId, /^[0-9a-f-]{36}$/);
      const originalCount = Number(sql('select count(*) from radar_searches'));
      sql(`update ai_answers set answer = 'Changed corpus evidence ${domain}' where run_id = '${runId}'`);
      await page.reload({ waitUntil: 'domcontentloaded' });
      await page.locator('.radar-history-item').filter({ hasText: domain }).first().getByRole('link', { name: 'Open saved result', exact: true }).click();
      const saved = page.locator('.radar-saved-result');
      await saved.waitFor();
      await page.waitForFunction(() => document.querySelector('.radar-saved-result')?.textContent.includes('Original saved evidence'));
      assert.ok(!(await saved.textContent()).includes('Changed corpus evidence'));
      assert.equal(Number(sql('select count(*) from radar_searches')), originalCount, 'Opening must not save or recompute');
      assert.equal(await page.locator('.radar-form input[name="domain"]').inputValue(), domain);
      assert.equal(await page.locator('select[name="engine"]').inputValue(), 'perplexity');
      assert.equal(await page.locator('input[name="country"]').inputValue(), 'pl');
      assert.equal(await page.locator('input[name="language"]').inputValue(), 'pl');
      assert.equal(await page.locator('input[name="subdomains"]').isChecked(), true);
      const savedUrl = page.url();
      await page.reload({ waitUntil: 'domcontentloaded' });
      await saved.waitFor();
      await page.waitForFunction(() => document.querySelector('.radar-saved-result')?.textContent.includes('Original saved evidence'));
      await saved.getByRole('button', { name: 'Run again', exact: true }).click();
      await page.waitForFunction(() => document.body.textContent.includes('Changed corpus evidence'));
      assert.equal(Number(sql('select count(*) from radar_searches')), originalCount + 1, 'Rerun saves a separate snapshot');
      await page.goto(savedUrl, { waitUntil: 'domcontentloaded' });
      await page.waitForFunction(() => document.querySelector('.radar-saved-result')?.textContent.includes('Original saved evidence'));
      await page.locator('.radar-history').screenshot({ path: join(output, `${engine}-history-desktop.png`) });
      await page.setViewportSize({ width: 390, height: 844 });
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), 'Mobile no overflow');
      await saved.scrollIntoViewIfNeeded();
      await page.screenshot({ path: join(output, `${engine}-saved-mobile.png`) });
      const beforeInvalid = Number(sql('select count(*) from radar_searches'));
      for (const badId of ['not-a-uuid', '00000000-0000-0000-0000-000000000000']) {
        await page.goto(`${base}/radar?saved=${badId}`, { waitUntil: 'domcontentloaded' });
        await page.locator('.error').filter({ hasText: /saved search/i }).waitFor();
      }
      await page.goto(`${base}/radar`, { waitUntil: 'domcontentloaded' });
      await page.locator('.radar-form input[name="domain"]').fill('not a host');
      await page.getByRole('button', { name: 'Search local corpus', exact: true }).click();
      await page.locator('.error').waitFor();
      assert.equal(Number(sql('select count(*) from radar_searches')), beforeInvalid, 'Invalid requests must not create history');
      await page.locator('.radar-form input[name="domain"]').fill(`missing-${engine}.example`);
      await page.getByRole('button', { name: 'Search local corpus', exact: true }).click();
      await page.locator('.radar-history-item').filter({ hasText: `missing-${engine}.example` }).waitFor();
      assert.equal(Number(sql('select count(*) from radar_searches')), beforeInvalid + 1, 'Empty successful search is still saved');
      sql(`insert into radar_searches (id, domain, engine, country, language, subdomains, result_snapshot)
        select gen_random_uuid(), domain, engine, country, language, subdomains, result_snapshot
        from radar_searches cross join generate_series(1, 21) where id = '${savedId}'`);
      await page.goto(`${base}/radar`, { waitUntil: 'domcontentloaded' });
      await page.waitForFunction(() => document.querySelectorAll('.radar-history-item').length === 20);
      const newestIds = await page.locator('.radar-history-item').evaluateAll(items => items.map(item => item.dataset.searchId));
      await page.getByRole('button', { name: 'Older searches', exact: true }).click();
      await page.waitForFunction(ids => {
        const entries = [...document.querySelectorAll('.radar-history-item')];
        return entries.length > 0 && entries.every(item => !ids.includes(item.dataset.searchId));
      }, newestIds);
      assert.ok(await page.locator(`.radar-history-item[data-search-id="${savedId}"]`).count(), 'Original saved search remains accessible on an older page');
      await page.getByRole('button', { name: 'Newer searches', exact: true }).click();
      await page.waitForFunction(id => document.querySelector('.radar-history-item')?.dataset.searchId === id, newestIds[0]);
      assert.deepEqual(errors, []);
      console.log(`PASS ${engine}: automatic DB save, restored filters, immutable replay after corpus change/reload, rerun new snapshot, mobile layout`);
      await page.close();
    } catch (error) {
      if (page && !page.isClosed()) {
        await page.screenshot({ path: join(output, `${engine}-failure.png`) }).catch(() => {});
        await writeFile(join(output, `${engine}-failure.html`), await page.content()).catch(() => {});
      }
      console.error(`Failure artifacts: ${output}`);
      throw error;
    } finally { await browser.close(); }
  }
  console.log(`PASS Radar history workflow. Artifacts: ${output}`);
} finally {
  server.kill('SIGTERM');
  await closed;
  await writeFile(join(output, 'server.log'), log);
  if (process.env.ATP_KEEP_TEST_DATABASE !== '1') execFileSync('dropdb', [db]);
  else console.log(`Retained test database ${db}`);
}
