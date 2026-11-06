// Read-only acceptance against the running app, not an isolated fixture server.
import { chromium, webkit } from 'playwright';
import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
const base = process.env.ATP_LIVE_BASE_URL;
assert.match(base || '', /^http:\/\/(localhost|127\.0\.0\.1):\d+\/?$/);
const out = process.env.JCODE_SCRATCH_DIR;
if (out) await mkdir(out, { recursive: true });
for (const [engine, type] of Object.entries({ chromium, webkit })) {
  const browser = await type.launch();
  try {
    for (const width of [1440, 390]) {
      const page = await browser.newPage({ viewport: { width, height: 1000 } });
      const errors = [];
      page.on('pageerror', e => errors.push(e.message));
      await page.goto(base, { waitUntil: 'domcontentloaded' });
      await page.locator('.app-sidebar').waitFor();
      const href = await page.locator('main a[href^="/search/"]').first().getAttribute('href');
      assert.ok(href, 'A real saved search is required for live acceptance');
      await page.goto(new URL(href, base).href, { waitUntil: 'domcontentloaded' });
      const tab = page.locator('[role="tab"]').first();
      await tab.waitFor({ state: 'attached' });
      const toggle = page.locator('#sidebar-menu-toggle');
      if (await toggle.isVisible()) await toggle.click();
      await tab.click();
      const wheel = page.locator('.wheel[role="tabpanel"]:not([hidden])');
      await wheel.locator('.wheel-svg').waitFor();
      await page.waitForFunction(() => {
        const panel = document.querySelector('.wheel[role="tabpanel"]:not([hidden])');
        const rect = panel?.getBoundingClientRect();
        return rect && rect.top >= -1 && rect.top < 160;
      });
      assert.equal(await wheel.count(), 1);
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1), 'No horizontal overflow');
      assert.deepEqual(errors, [], 'No SSR/WASM hydration exceptions on the live server');
      if (out) await page.screenshot({ path: `${out}/live-fixed-${new URL(base).port}-${engine}-${width}.png` });
      console.log(`PASS live ${new URL(base).port} ${engine} ${width}: sidebar, real saved result, selected wheel visible, no overflow or hydration errors`);
      await page.close();
    }
  } finally { await browser.close(); }
}
