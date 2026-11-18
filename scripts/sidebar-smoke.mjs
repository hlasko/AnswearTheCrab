// Real-app sidebar acceptance. Requires chart-smoke fixtures in a disposable DB.
import { chromium, webkit } from 'playwright';
import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
import { join } from 'node:path';

const base = process.env.ATP_CHART_BASE_URL;
const db = process.env.ATP_CHART_TEST_DATABASE_URL;
if (process.env.ATP_SMOKE_ALLOW_FIXTURES !== '1' || !/^postgresql:\/\/\/atp_chart_[a-z0-9_]+$/.test(db || '')
    || !/^http:\/\/(localhost|127\.0\.0\.1)(:\d+)?\/?$/.test(base || '')) {
  throw new Error('Use an explicitly opted-in disposable atp_chart_* database and local app server.');
}
const engineName = process.env.ATP_CHART_BROWSER === 'webkit' ? 'webkit' : 'chromium';
const browser = await ({ chromium, webkit }[engineName]).launch();
const errors = [];
const failures = [];
let page;
try {
  page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
  page.setDefaultTimeout(15000);
  page.on('pageerror', error => errors.push(error.message));
  page.on('response', response => {
    if (response.status() >= 400 && ['document', 'script', 'stylesheet', 'image', 'font'].includes(response.request().resourceType())) {
      failures.push(`${response.status()} ${new URL(response.url()).pathname}`);
    }
  });
  const sidebar = page.locator('.app-sidebar');
  const toggle = page.locator('#sidebar-menu-toggle');
  const primary = page.locator('.site-nav');
  const openMenu = async () => {
    if (await toggle.isVisible() && await toggle.getAttribute('aria-expanded') !== 'true') await toggle.click();
  };
  const active = async href => {
    const link = primary.locator(`a[href="${href}"]`);
    await page.waitForFunction(href => document.querySelector(`.site-nav a[href="${href}"]`)?.getAttribute('aria-current') === 'page', href);
    assert.equal(await primary.locator('a[aria-current="page"]').count(), 1);
    return link;
  };
  const screenshot = async name => {
    const output = process.env.ATP_CHART_ARTIFACT_DIR || process.env.JCODE_SCRATCH_DIR;
    if (output) {
      await mkdir(output, { recursive: true });
      await page.screenshot({ path: join(output, `sidebar-${engineName}-${name}.png`) });
    }
  };

  await page.goto(base + '/research', { waitUntil: 'networkidle' });
  await active('/research');
  await page.evaluate(() => { window.sidebarNavigationMarker = 'retained'; });
  assert.ok(await sidebar.isVisible());
  assert.equal(await toggle.isVisible(), false);
  const sidebarBox = await sidebar.boundingBox();
  const mainBox = await page.locator('main').boundingBox();
  assert.ok(sidebarBox.x < mainBox.x && sidebarBox.x + sidebarBox.width <= mainBox.x + 2);
  assert.ok(sidebarBox.width >= 200 && sidebarBox.width <= 320);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1));
  await screenshot('desktop-home');
  for (const [label, href] of [['Content briefs', '/briefs'], ['Keyword gap', '/gap'], ['YouTube', '/youtube'], ['Pages', '/pages'], ['Radar', '/radar'], ['Research', '/research']]) {
    await primary.getByRole('link', { name: label, exact: true }).click();
    await page.waitForURL(url => url.pathname === href);
    await active(href);
    await page.locator('main h1').first().waitFor();
    assert.equal(await page.evaluate(() => window.sidebarNavigationMarker), 'retained');
    assert.ok(!(await page.locator('main').innerText()).includes('Page not found.'));
  }
  console.log('PASS sidebar primary routes: real SPA navigation and one active route');

  // Real existing MySite form, only in the opted-in disposable database.
  if (await sidebar.locator('.mysite').isVisible()) await sidebar.locator('.mysite').click();
  await sidebar.locator('.mysite-input').fill('sidebar-example.test');
  await sidebar.getByRole('button', { name: 'Save', exact: true }).click();
  await sidebar.locator('.mysite').filter({ hasText: 'sidebar-example.test' }).waitFor();
  await page.reload({ waitUntil: 'networkidle' });
  await sidebar.locator('.mysite').filter({ hasText: 'sidebar-example.test' }).waitFor();
  console.log('PASS sidebar MySite: native form save and persistence after reload');

  const resultPath = '/search/77777777-7777-4777-8777-777777777777';
  await page.goto(base + resultPath, { waitUntil: 'networkidle' });
  await active('/research');
  await page.getByRole('tab', { name: /^Questions/ }).waitFor();
  assert.equal(await page.locator('.wheel:visible').count(), 1);
  await screenshot('desktop-result');
  await page.setViewportSize({ width: 1280, height: 600 });
  await primary.getByRole('link', { name: 'Radar', exact: true }).click();
  await page.waitForURL(url => url.pathname === '/radar');
  await active('/radar');
  await sidebar.locator('.mysite').scrollIntoViewIfNeeded();
  assert.ok(await sidebar.locator('.mysite').isVisible());
  console.log('PASS sidebar short desktop: last navigation items and site control reachable');

  for (const width of [320, 390, 768]) {
    await page.setViewportSize({ width, height: 844 });
    await page.goto(base + resultPath, { waitUntil: 'networkidle' });
    await toggle.waitFor({ state: 'visible' });
    assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
    assert.equal(await primary.getByRole('link', { name: 'Research', exact: true }).isVisible(), false);
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1));
    await openMenu();
    assert.equal(await toggle.getAttribute('aria-expanded'), 'true');
    assert.ok(await primary.getByRole('link', { name: 'Research', exact: true }).isVisible());
    await page.getByRole('tab', { name: /^Prepositions/ }).click();
    await page.locator('#cat-prepositions:visible .chart-ready').waitFor();
    assert.equal(await page.locator('.wheel:visible').count(), 1);
    await openMenu();
    await screenshot(`mobile-${width}-open`);
    await page.keyboard.press('Escape');
    assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
    assert.ok(await toggle.evaluate(el => document.activeElement === el));
    await page.keyboard.press('Tab');
    assert.equal(await page.evaluate(() => Boolean(document.activeElement?.closest('.site-nav'))), false);
    await openMenu();
    await primary.getByRole('link', { name: 'Radar', exact: true }).click();
    await page.waitForURL(url => url.pathname === '/radar');
    assert.equal(await toggle.getAttribute('aria-expanded'), 'false');
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1));
    await openMenu();
    await active('/radar');
    assert.equal(await page.getByRole('tab').count(), 0, 'Result categories must not leak into another route');
    await page.keyboard.press('Escape');
  }
  assert.deepEqual(errors, []);
  assert.deepEqual(failures, []);
  console.log(`PASS ${engineName} sidebar mobile: disclosure, Escape/focus, route-close, wheel switch, 320/390/768px, no hydration or asset errors`);
} catch (error) {
  const output = process.env.ATP_CHART_ARTIFACT_DIR || process.env.JCODE_SCRATCH_DIR;
  if (page && output) {
    await mkdir(output, { recursive: true });
    await page.screenshot({ path: join(output, `sidebar-${engineName}-failure.png`) }).catch(() => {});
  }
  throw error;
} finally {
  await browser.close();
}
