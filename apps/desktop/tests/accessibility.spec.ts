import { expect, test } from '@playwright/test';
import { accessibilityViolations } from './axe';
import { openScreen, screens } from './screens';

// Every screen of the wizard, in both themes, at the window's default size.
test.use({ viewport: { width: 1280, height: 800 }, timezoneId: 'UTC', locale: 'en-US' });

for (const scheme of ['light', 'dark'] as const) {
  for (const screen of screens) {
    test(`${scheme}: ${screen.name} has no WCAG 2.1 A or AA violations`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await openScreen(page, screen.name);
      expect(await accessibilityViolations(page)).toEqual([]);
    });
  }
}

test('each step moves focus to its heading, and the wizard works from the keyboard', async ({ page }) => {
  await openScreen(page, 'home');
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'Back up this PC' })).toBeFocused();
  await page.keyboard.press('Enter');
  const heading = page.getByRole('heading', { name: 'Whose files should be carried?' });
  await expect(heading).toBeFocused();
  // The signed-in profile is the first thing reached.
  await page.keyboard.press('Tab');
  await expect(page.getByRole('checkbox', { name: /Ann/ })).toBeFocused();
  await page.keyboard.press('Space');
  await expect(page.getByRole('checkbox', { name: /Ann/ })).not.toBeChecked();
  await expect(page.getByRole('button', { name: 'Next' })).toBeDisabled();
});
