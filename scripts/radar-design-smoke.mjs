// Read-only visual acceptance on an existing app with at least one saved Radar result.
import { chromium, webkit } from 'playwright';
import assert from 'node:assert/strict';
import { mkdir } from 'node:fs/promises';
const base = process.env.ATP_LIVE_BASE_URL;
assert.match(base || '', /^http:\/\/(localhost|127\.0\.0\.1):\d+\/?$/);
const output = process.env.JCODE_SCRATCH_DIR;
assert.ok(output, 'Set JCODE_SCRATCH_DIR for visual evidence');
await mkdir(output, { recursive: true });
for (const [name, type] of Object.entries({ chromium, webkit })) {
  const browser = await type.launch();
  let page;
  try {
    page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    await page.goto(`${base}/radar`, { waitUntil: 'domcontentloaded' });
    const link = page.locator('.radar-history-item a').first();
    await link.waitFor();
    const path = await link.getAttribute('href');
    await page.goto(new URL(path, base).href, { waitUntil: 'domcontentloaded' });
    await page.locator('.radar-record').first().waitFor();
    for (const width of [1440, 2770, 1024, 768, 390, 320]) {
      await page.setViewportSize({ width, height: 1000 });
      await page.evaluate(() => scrollTo(0, 0));
      const layout = await page.evaluate(() => {
        const box = selector => {
          const r = document.querySelector(selector).getBoundingClientRect();
          return { x: r.x, y: r.y, right: r.right, bottom: r.bottom, width: r.width };
        };
        return { page: box('.radar-page'), sidebar: box('.app-sidebar'),
          results: box('.radar-result-status'), history: box('.radar-history'), record: box('.radar-record'),
          overflow: document.documentElement.scrollWidth - innerWidth,
          controls: [...document.querySelectorAll('.radar-form input:not([type="checkbox"]), .radar-form select')].map(e => e.getBoundingClientRect().height),
          dates: [...document.querySelectorAll('.radar-page time')].filter(e => e.getClientRects().length).map(e => ({ label: e.textContent, machine: e.getAttribute('datetime') })) };
      });
      assert.ok(layout.overflow <= 1, `${name}/${width}: no horizontal overflow`);
      if (width >= 1440) {
        assert.ok(layout.page.x - layout.sidebar.right <= 80, 'Content must sit beside the sidebar, not float in the middle of ultrawide screens');
        assert.ok(layout.history.x >= layout.results.right - 1, 'History is a separate right-hand rail');
        assert.ok(layout.record.y < 900, 'First evidence should be visible without scrolling past history and warnings');
      }
      if (width <= 1100) assert.ok(layout.history.y >= layout.results.bottom - 1, 'Narrow layouts put results before saved history');
      assert.ok(Math.min(...layout.controls) >= 40, 'Inputs and engine selector have usable consistent height');
      assert.ok(Math.max(...layout.controls) - Math.min(...layout.controls) <= 4, 'Consistent control sizing');
      assert.ok(layout.dates.length > 0);
      for (const date of layout.dates) {
        assert.ok(date.machine, 'Keep machine-readable dates');
        assert.ok(!/T\d\d:|\.\d{4,}/.test(date.label), 'Display readable dates, not raw microsecond timestamps');
      }
      await page.screenshot({ path: `${output}/radar-design-${new URL(base).port}-${name}-${width}.png` });
      console.log(`PASS ${name} ${width}: aligned content, responsive history/results, consistent controls, readable dates, no overflow; first result y=${Math.round(layout.record.y)}`);
    }
    assert.deepEqual(errors, []);
  } catch (error) {
    if (page) await page.screenshot({ path: `${output}/radar-design-${name}-failure.png` }).catch(() => {});
    throw error;
  } finally { await browser.close(); }
}
