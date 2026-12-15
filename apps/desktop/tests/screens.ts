import type { Page } from '@playwright/test';
import { openWithMockIpc, type Scenario } from './mock-ipc';

const click = (page: Page, name: string) => page.getByRole('button', { name }).click();

/** Opens the destination step with a drive chosen and a password entered. */
async function destination(page: Page) {
  await click(page, 'Back up this PC');
  await click(page, 'Next');
  await page.getByText('Mozilla Firefox').waitFor();
  await click(page, 'Next');
  await click(page, 'Next');
  await page.getByRole('radio', { name: /SANDISK/ }).check();
  await page.getByLabel('Password', { exact: true }).fill('correct horse');
  await page.getByLabel('Password again').fill('correct horse');
}

async function contents(page: Page) {
  await click(page, 'Restore to this PC');
  await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
  await click(page, 'Open backup');
  await page.getByRole('heading', { name: 'What should be put back?' }).waitFor();
}

/** Every screen of the wizard, by name, with how to reach it from a fresh page. */
export const screens: { name: string; open: (page: Page) => Promise<void>; scenario?: Scenario }[] = [
  { name: 'home', open: async () => {} },
  { name: 'backup-profiles', open: page => click(page, 'Back up this PC') },
  {
    name: 'backup-applications',
    open: async page => {
      await click(page, 'Back up this PC');
      await click(page, 'Next');
      await page.getByText('Mozilla Firefox').waitFor();
    },
  },
  {
    name: 'backup-settings',
    open: async page => {
      await click(page, 'Back up this PC');
      await click(page, 'Next');
      await click(page, 'Next');
      await page.getByText('Light app theme').waitFor();
    },
  },
  { name: 'backup-destination', open: destination },
  {
    name: 'backup-no-password',
    open: async page => {
      await destination(page);
      await page.getByRole('checkbox', { name: /Protect the backup with a password/ }).uncheck();
    },
  },
  {
    name: 'backup-another-pc',
    open: async page => {
      await destination(page);
      await page.getByRole('radio', { name: 'Another PC' }).check();
      await page.getByRole('radio', { name: /NEW-PC/ }).waitFor();
      await page.getByLabel('Code shown on the new PC').fill('4821 7736');
    },
  },
  {
    name: 'backup-running',
    open: async page => {
      await destination(page);
      await click(page, 'Start backup');
      await page.getByRole('heading', { name: 'Backing up' }).waitFor();
    },
  },
  {
    name: 'backup-complete',
    open: async page => {
      await destination(page);
      await click(page, 'Start backup');
      await page.getByRole('heading', { name: 'The backup is complete' }).waitFor();
      await page.getByText('2 items were skipped').click();
    },
  },
  {
    name: 'restore-choose',
    open: async page => {
      await click(page, 'Restore to this PC');
      await click(page, 'Open backup');
      await page.getByRole('alert').waitFor();
    },
  },
  { name: 'restore-contents', open: contents },
  // The same screen when the backup may not fit on the drive it goes to.
  { name: 'restore-little-room', open: contents, scenario: { littleRoom: true } },
  {
    name: 'restore-receive',
    open: async page => {
      await click(page, 'Restore to this PC');
      await click(page, 'Receive from another PC');
      await page.getByText('4821 7736').waitFor();
    },
  },
  {
    name: 'restore-complete',
    open: async page => {
      await contents(page);
      await click(page, 'Start restore');
      await page.getByRole('heading', { name: 'The restore is complete' }).waitFor();
    },
  },
];

/** Opens the app on a sample PC and goes to the named screen. */
export async function openScreen(page: Page, name: string) {
  const screen = screens.find(s => s.name === name)!;
  await openWithMockIpc(page, screen.scenario);
  await page.getByRole('heading', { name: 'Move to a new PC' }).waitFor();
  await page.getByRole('button', { name: 'Back up this PC' }).waitFor();
  await screen.open(page);
}
