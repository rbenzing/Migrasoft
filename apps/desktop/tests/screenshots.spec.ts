import { test } from '@playwright/test';
import { openScreen } from './screens';

// Regenerates the README pictures. Run with `npm run screenshots`; skipped otherwise.
test.skip(!process.env.MIGRASOFT_SCREENSHOTS, 'only when regenerating the README screenshots');
test.use({ viewport: { width: 1280, height: 800 }, timezoneId: 'UTC', locale: 'en-US' });

const shown = ['home', 'backup-profiles', 'backup-applications', 'backup-destination', 'backup-another-pc', 'backup-complete', 'restore-receive', 'restore-contents', 'restore-complete'];

for (const scheme of ['light', 'dark'] as const) {
  for (const name of shown) {
    test(`${name} (${scheme})`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await openScreen(page, name);
      // A button caught while it changes colour gave a different picture every run.
      await page.screenshot({ path: `../../docs/screenshots/${name}-${scheme}.png`, animations: 'disabled' });
    });
  }
}
