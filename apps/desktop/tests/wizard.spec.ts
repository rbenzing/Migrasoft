import { expect, test, type Page } from '@playwright/test';
import { lastCall, openWithMockIpc } from './mock-ipc';
import { openScreen, screens } from './screens';

// Dates are shown in the user's time zone; the tests fix one so the expected text is stable.
test.use({ timezoneId: 'UTC', locale: 'en-US' });

const next = (page: Page) => page.getByRole('button', { name: 'Next' }).click();

/** Walks the backup wizard to the destination step with the defaults. */
async function toDestination(page: Page) {
  await page.getByRole('button', { name: 'Back up this PC' }).click();
  await next(page);
  await expect(page.getByRole('heading', { name: 'Which applications should be preserved?' })).toBeVisible();
  await expect(page.getByText('Mozilla Firefox')).toBeVisible();
  await next(page);
  await expect(page.getByText('3 settings: 2 set for you')).toBeVisible();
  await next(page);
  await expect(page.getByRole('heading', { name: 'Where should the backup go?' })).toBeVisible();
}

test.describe('back up', () => {
  test('the defaults carry the signed-in profile, every application, the settings, with a password', async ({ page }) => {
    await openWithMockIpc(page);
    await toDestination(page);
    const start = page.getByRole('button', { name: 'Start backup' });
    await expect(start).toBeDisabled();
    await page.getByRole('radio', { name: /SANDISK/ }).check();
    await expect(start).toBeDisabled();
    await page.getByLabel('Password', { exact: true }).fill('correct horse');
    await page.getByLabel('Password again').fill('correct hors');
    await expect(page.getByText('The two passwords are not the same.')).toBeVisible();
    await expect(start).toBeDisabled();
    await page.getByLabel('Password again').fill('correct horse');
    await start.click();

    await expect(page.getByRole('heading', { name: 'Backing up' })).toBeVisible();
    await expect(page.getByRole('status')).toContainText('Counting what to carry');
    await expect(page.getByRole('status')).toContainText('% · ');
    await expect(page.getByRole('status')).toContainText('of 57.3 GB');
    await expect(page.getByRole('progressbar', { name: 'Backing up progress' })).toBeVisible();
    // Written, then read back from the drive.
    await expect(page.getByRole('heading', { name: 'Checking the backup' })).toBeVisible();
    await expect(page.getByRole('progressbar', { name: 'Checking progress' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'The backup is complete' })).toBeVisible();
    await expect(page.getByText('Read back from the drive and found whole.')).toBeVisible();
    await expect(page.getByText('E:\\Migrasoft Backup OLD-PC 2026-12-14')).toBeVisible();
    await expect(page.getByText('48,213 files in 3,120 folders, 57.3 GB')).toBeVisible();
    await expect(page.getByText('Encrypted with your password')).toBeVisible();
    await expect(page.getByText('Not read from a Windows snapshot (Migrasoft was not started as administrator). A file that was open in another program is in the skipped list below.')).toBeVisible();
    await page.getByText('2 items were skipped').click();
    await expect(page.getByText('an online-only file (not downloaded)')).toBeVisible();

    const { request } = await lastCall(page, 'wizard_start_backup');
    expect(request.profiles).toEqual(['C:\\Users\\Ann']);
    expect(request.folders).toEqual([]);
    expect(request.applications.map((a: { name: string }) => a.name)).toEqual(['Mozilla Firefox', 'Slack', 'Contoso Accounting', 'PuTTY release 0.81']);
    expect(request.other_data).toEqual([]);
    expect(request.settings).toBe(true);
    expect(request.destination).toBe('E:\\');
    expect(request.password).toBe('correct horse');

    await page.getByRole('button', { name: 'Done' }).click();
    await expect(page.getByRole('heading', { name: 'Move to a new PC' })).toBeVisible();
  });

  test('the user can add folders, drop applications and settings, and go without a password', async ({ page }) => {
    await openWithMockIpc(page);
    await page.getByRole('button', { name: 'Back up this PC' }).click();
    await page.getByLabel('Folder to add').fill('D:\\Projects');
    await page.getByRole('button', { name: 'Add folder' }).click();
    await page.getByLabel('Folder to add').fill('D:\\Photos');
    await page.getByLabel('Folder to add').press('Enter');
    await page.getByRole('button', { name: 'Remove D:\\Photos' }).click();
    await next(page);

    await page.getByRole('checkbox', { name: /Slack/ }).uncheck();
    await page.getByRole('checkbox', { name: 'Roaming\\NuGet' }).check();
    await next(page);
    await page.getByRole('checkbox', { name: /Carry Windows settings/ }).uncheck();
    await next(page);

    await page.getByRole('radio', { name: /SANDISK/ }).check();
    await page.getByRole('checkbox', { name: /Protect the backup with a password/ }).uncheck();
    await expect(page.getByText('anyone who has this drive can read everything')).toBeVisible();
    await page.getByRole('button', { name: 'Start backup' }).click();
    await expect(page.getByRole('heading', { name: 'The backup is complete' })).toBeVisible();

    const { request } = await lastCall(page, 'wizard_start_backup');
    expect(request.folders).toEqual(['D:\\Projects']);
    expect(request.applications.map((a: { name: string }) => a.name)).toEqual(['Mozilla Firefox', 'Contoso Accounting', 'PuTTY release 0.81']);
    expect(request.other_data).toEqual([['AppData', 'Roaming', 'NuGet']]);
    expect(request.settings).toBe(false);
    expect(request.password).toBeNull();
  });

  test("another person's profile needs administrator rights, and a refusal is explained", async ({ page }) => {
    await openWithMockIpc(page, { elevationGranted: false });
    await page.getByRole('button', { name: 'Back up this PC' }).click();
    await expect(page.getByRole('checkbox', { name: /Ann/ })).toBeChecked();
    await expect(page.getByRole('checkbox', { name: /Ben/ })).toBeDisabled();
    await page.getByRole('button', { name: 'Restart as administrator' }).click();
    await expect(page.getByRole('alert')).toContainText('only your own profile can be chosen');
  });

  test('with administrator rights every profile can be chosen', async ({ page }) => {
    await openWithMockIpc(page, { elevated: true });
    await page.getByRole('button', { name: 'Back up this PC' }).click();
    await expect(page.getByRole('button', { name: 'Restart as administrator' })).toHaveCount(0);
    await page.getByRole('checkbox', { name: /Ben/ }).check();
    await next(page);
    expect((await lastCall(page, 'wizard_applications')).profiles).toEqual(['C:\\Users\\Ann', 'C:\\Users\\Ben']);
  });

  test('with administrator rights open files are read from a snapshot, and the result says so', async ({ page }) => {
    await openWithMockIpc(page, { elevated: true });
    await toDestination(page);
    await expect(page.getByText('are read from a Windows snapshot, so they are included')).toBeVisible();
    await expect(page.getByText('Close your other applications first')).toHaveCount(0);
    await page.getByRole('radio', { name: /SANDISK/ }).check();
    await page.getByRole('checkbox', { name: /Protect the backup with a password/ }).uncheck();
    await page.getByRole('button', { name: 'Start backup' }).click();
    await expect(page.getByRole('heading', { name: 'The backup is complete' })).toBeVisible();
    await expect(page.getByText('Read from a Windows snapshot, so files open in other programs are included.')).toBeVisible();
    // The online-only file is still skipped: a snapshot does not download it.
    await expect(page.getByText('1 item was skipped')).toBeVisible();
  });

  test('without administrator rights the user is told how to include open files', async ({ page }) => {
    await openWithMockIpc(page);
    await toDestination(page);
    await expect(page.getByText('To include open files, start Migrasoft as administrator.')).toBeVisible();
  });

  test('nothing chosen cannot go on, and no drive is explained', async ({ page }) => {
    await openWithMockIpc(page, { noDrives: true });
    await page.getByRole('button', { name: 'Back up this PC' }).click();
    await page.getByRole('checkbox', { name: /Ann/ }).uncheck();
    await expect(page.getByRole('button', { name: 'Next' })).toBeDisabled();
    await page.getByRole('checkbox', { name: /Ann/ }).check();
    await next(page);
    await next(page);
    await next(page);
    await expect(page.getByText('No drive is ready.')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Start backup' })).toBeDisabled();
  });

  test('a failed backup says why, and going back keeps every choice', async ({ page }) => {
    await openWithMockIpc(page, { outcome: 'failed' });
    await page.getByRole('button', { name: 'Back up this PC' }).click();
    await page.getByLabel('Folder to add').fill('D:\\Projects');
    await page.getByRole('button', { name: 'Add folder' }).click();
    await next(page);
    await page.getByRole('checkbox', { name: /Slack/ }).uncheck();
    await next(page);
    await next(page);
    await page.getByRole('radio', { name: /SANDISK/ }).check();
    await page.getByLabel('Password', { exact: true }).fill('correct horse');
    await page.getByLabel('Password again').fill('correct horse');
    await page.getByRole('button', { name: 'Start backup' }).click();
    await expect(page.getByRole('heading', { name: 'The backup did not finish' })).toBeVisible();
    await expect(page.getByRole('alert')).toContainText('not enough space');
    await expect(page.getByText(
      'A log of what Migrasoft did was saved as C:\\Users\\Ann\\AppData\\Local\\org.migrasoft.app\\logs\\Migrasoft.log',
    )).toBeVisible();
    // Nothing is claimed about the drive that the app cannot know.
    await expect(page.getByText('Nothing was left on the drive.')).toHaveCount(0);

    await page.getByRole('button', { name: 'Back', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Where should the backup go?' })).toBeVisible();
    await expect(page.getByRole('radio', { name: /SANDISK/ })).toBeChecked();
    await expect(page.getByLabel('Password', { exact: true })).toHaveValue('correct horse');
    await page.getByRole('button', { name: 'Start backup' }).click();
    await expect(page.getByRole('heading', { name: 'Backing up' })).toBeVisible();
    const { request } = await lastCall(page, 'wizard_start_backup');
    expect(request.folders).toEqual(['D:\\Projects']);
    expect(request.applications.map((a: { name: string }) => a.name)).toEqual(['Mozilla Firefox', 'Contoso Accounting', 'PuTTY release 0.81']);
  });

  test('a password too short to protect anything is not accepted', async ({ page }) => {
    await openWithMockIpc(page);
    await toDestination(page);
    await page.getByRole('radio', { name: /SANDISK/ }).check();
    await page.getByLabel('Password', { exact: true }).fill('seven77');
    await page.getByLabel('Password again').fill('seven77');
    await expect(page.getByText('Use at least 8 characters.')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Start backup' })).toBeDisabled();
  });

  test('when the applications cannot be read the user is told what that means, and none are sent', async ({ page }) => {
    await openWithMockIpc(page, { noApplications: true, noSettings: true });
    await page.getByRole('button', { name: 'Back up this PC' }).click();
    await next(page);
    await expect(page.getByRole('alert')).toContainText('could not be read');
    await expect(page.getByText('no application data is carried and nothing is listed to install again')).toBeVisible();
    await next(page);
    // The settings could not be read either: the box cannot be left ticked.
    await expect(page.getByText('The settings could not be read, so they are not carried.')).toBeVisible();
    await expect(page.getByRole('checkbox', { name: /Carry Windows settings/ })).not.toBeChecked();
    await expect(page.getByRole('checkbox', { name: /Carry Windows settings/ })).toBeDisabled();
    await next(page);
    await page.getByRole('radio', { name: /SANDISK/ }).check();
    await page.getByRole('checkbox', { name: /Protect the backup with a password/ }).uncheck();
    await page.getByRole('button', { name: 'Start backup' }).click();
    await expect(page.getByRole('heading', { name: 'The backup is complete' })).toBeVisible();
    const { request } = await lastCall(page, 'wizard_start_backup');
    expect(request.applications).toEqual([]);
    expect(request.settings).toBe(false);
  });

  test('someone who is not an administrator is told to sign in as one, not offered a restart', async ({ page }) => {
    await openWithMockIpc(page, { standardUser: true });
    await page.getByRole('button', { name: 'Back up this PC' }).click();
    await expect(page.getByText('Sign in to Windows as an administrator and start Migrasoft there.')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Restart as administrator' })).toHaveCount(0);
  });

  test('a backup that cannot start keeps the user on the destination step with the reason', async ({ page }) => {
    await openWithMockIpc(page, { outcome: 'failed' });
    await toDestination(page);
    await page.getByRole('radio', { name: /Windows \(C:\)/ }).check();
    await page.getByRole('checkbox', { name: /Protect the backup with a password/ }).uncheck();
    await page.getByRole('button', { name: 'Start backup' }).click();
    await expect(page.getByRole('alert')).toContainText('cannot be written inside');
    await expect(page.getByRole('heading', { name: 'Where should the backup go?' })).toBeVisible();
  });

  test('the check of a written backup can be skipped, and the result says it was', async ({ page }) => {
    await openWithMockIpc(page);
    await toDestination(page);
    await page.getByRole('radio', { name: /SANDISK/ }).check();
    await page.getByRole('checkbox', { name: /Protect the backup with a password/ }).uncheck();
    await page.getByRole('button', { name: 'Start backup' }).click();
    await page.getByRole('button', { name: 'Skip the check' }).click();
    await expect(page.getByRole('heading', { name: 'The backup is complete' })).toBeVisible();
    await expect(page.getByText('Not checked: you skipped the check.')).toBeVisible();
    await expect(page.getByText('Read back from the drive and found whole.')).toHaveCount(0);
  });

  test('a running backup can be stopped', async ({ page }) => {
    await openWithMockIpc(page);
    await toDestination(page);
    await page.getByRole('radio', { name: /SANDISK/ }).check();
    await page.getByRole('checkbox', { name: /Protect the backup with a password/ }).uncheck();
    await page.getByRole('button', { name: 'Start backup' }).click();
    await page.getByRole('button', { name: 'Stop the backup' }).click();
    await expect(page.getByRole('heading', { name: 'The backup was stopped' })).toBeVisible();
    expect(await lastCall(page, 'wizard_cancel')).toBeDefined();
  });
});

test.describe('send to another PC', () => {
  async function toAnotherPc(page: Page) {
    await toDestination(page);
    await page.getByRole('radio', { name: 'Another PC' }).check();
  }

  test('the PC that is found is chosen, and the code sends the backup to it', async ({ page }) => {
    await openWithMockIpc(page);
    await toAnotherPc(page);
    const start = page.getByRole('button', { name: 'Start sending' });
    await expect(page.getByRole('radio', { name: /NEW-PC/ })).toBeChecked();
    await expect(page.getByLabel('Address of the new PC')).toHaveValue('192.168.1.20:47474');
    await expect(start).toBeDisabled();
    await page.getByLabel('Code shown on the new PC').fill('4821');
    await expect(page.getByText('The code is eight digits.')).toBeVisible();
    await expect(start).toBeDisabled();
    await page.getByLabel('Code shown on the new PC').fill('4821 7736');
    await start.click();

    await expect(page.getByRole('heading', { name: 'Sending' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Everything was sent' })).toBeVisible();
    await expect(page.getByText('192.168.1.20', { exact: true })).toBeVisible();
    await expect(page.getByText('48,213 files in 3,120 folders, 57.3 GB')).toBeVisible();

    const sent = await lastCall(page, 'wizard_start_send');
    expect(sent.address).toBe('192.168.1.20:47474');
    expect(sent.code).toBe('4821 7736');
    // No drive and no password: the code is what protects a transfer.
    expect(sent.request.destination).toBe('');
    expect(sent.request.password).toBeNull();
    expect(sent.request.profiles).toEqual(['C:\\Users\\Ann']);
    expect(await lastCall(page, 'wizard_start_backup')).toBeUndefined();
  });

  test('a wrong code is reported, and the right one can be typed without starting over', async ({ page }) => {
    await openWithMockIpc(page);
    await toAnotherPc(page);
    await page.getByLabel('Code shown on the new PC').fill('00000000');
    await page.getByRole('button', { name: 'Start sending' }).click();
    await expect(page.getByRole('heading', { name: 'Sending did not finish' })).toBeVisible();
    await expect(page.getByRole('alert')).toContainText('not the one shown on the new PC');
    await expect(page.getByRole('heading', { name: 'Everything was sent' })).toHaveCount(0);

    await page.getByRole('button', { name: 'Back', exact: true }).click();
    await expect(page.getByLabel('Address of the new PC')).toHaveValue('192.168.1.20:47474');
    await page.getByLabel('Code shown on the new PC').fill('4821 7736');
    await page.getByRole('button', { name: 'Start sending' }).click();
    await expect(page.getByRole('heading', { name: 'Everything was sent' })).toBeVisible();
  });

  test('when no PC is found the address is typed, and a bad one keeps the user on the step', async ({ page }) => {
    await openWithMockIpc(page, { noPcs: true });
    await toAnotherPc(page);
    await expect(page.getByText('No PC is waiting yet.')).toBeVisible();
    await page.getByLabel('Code shown on the new PC').fill('48217736');
    await expect(page.getByRole('button', { name: 'Start sending' })).toBeDisabled();
    await page.getByLabel('Address of the new PC').fill('the new laptop');
    await page.getByRole('button', { name: 'Start sending' }).click();
    await expect(page.getByRole('alert')).toContainText("Enter the new PC's address");
    await expect(page.getByRole('heading', { name: 'Where should the backup go?' })).toBeVisible();
    await page.getByLabel('Address of the new PC').fill('169.254.7.7');
    await page.getByRole('button', { name: 'Start sending' }).click();
    await expect(page.getByRole('heading', { name: 'Everything was sent' })).toBeVisible();
    await page.getByRole('button', { name: 'Look again' }).isHidden();
  });
});

test.describe('receive from another PC', () => {
  test('the code is shown, the arriving backup is described, and it is put back as chosen', async ({ page }) => {
    await openWithMockIpc(page);
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('button', { name: 'Receive from another PC' }).click();
    await expect(page.getByRole('heading', { name: 'Waiting for the old PC' })).toBeVisible();
    await expect(page.getByRole('status')).toHaveText('4821 7736');
    await expect(page.getByText('169.254.7.7')).toBeVisible();

    await expect(page.getByRole('heading', { name: 'What should be put back?' })).toBeVisible();
    await expect(page.getByText('Backup of OLD-PC, made December 14, 2026.')).toBeVisible();
    await page.getByRole('checkbox', { name: /Projects/ }).uncheck();
    await page.getByRole('button', { name: 'Start restore' }).click();
    await expect(page.getByRole('heading', { name: 'The restore is complete' })).toBeVisible();

    expect((await lastCall(page, 'wizard_continue_receive')).request).toEqual({
      targets: ['C:\\Users\\Ann', null],
      replace_existing: false,
      replace_application_data: true,
      settings: true,
    });
    // Asked to listen once, however often the screen was drawn.
    const starts = await page.evaluate(() => (window as any).__calls.filter((c: { cmd: string }) => c.cmd === 'wizard_start_receive').length);
    expect(starts).toBe(1);
  });

  test('waiting can be cancelled, which stops this PC listening', async ({ page }) => {
    await openWithMockIpc(page);
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('button', { name: 'Receive from another PC' }).click();
    await expect(page.getByRole('status')).toHaveText('4821 7736');
    await page.getByRole('button', { name: 'Cancel' }).click();
    await expect(page.getByRole('heading', { name: 'Move to a new PC' })).toBeVisible();
    expect(await lastCall(page, 'wizard_cancel')).toBeDefined();
  });

  test('a PC that cannot listen says so', async ({ page }) => {
    await openWithMockIpc(page, { cannotReceive: true });
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('button', { name: 'Receive from another PC' }).click();
    await expect(page.getByRole('heading', { name: 'This PC could not start receiving' })).toBeVisible();
    await expect(page.getByRole('alert')).toContainText('could not start listening');
  });
});

test.describe('restore', () => {
  test('two profiles in a backup are never put into one: each goes to its namesake or is left out', async ({ page }) => {
    await openWithMockIpc(page, { twoProfiles: true });
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('radio', { name: /2026-12-01/ }).check();
    await page.getByRole('button', { name: 'Open backup' }).click();
    // Ann is signed in. Ben's profile exists here but needs administrator rights, so it starts left out.
    await expect(page.getByRole('checkbox', { name: /Ann/ })).toBeChecked();
    await expect(page.getByRole('checkbox', { name: /Ben/ })).not.toBeChecked();
    await expect(page.getByText("Putting files into another person's profile needs administrator rights.")).toBeVisible();
    await expect(page.getByRole('button', { name: 'Restart as administrator' })).toBeVisible();
    await page.getByRole('button', { name: 'Start restore' }).click();
    await expect(page.getByRole('heading', { name: 'The restore is complete' })).toBeVisible();
    expect((await lastCall(page, 'wizard_start_restore')).request.targets).toEqual(['C:\\Users\\Ann', null, 'D:\\Projects']);
  });

  test('with administrator rights each of two profiles goes into its own', async ({ page }) => {
    await openWithMockIpc(page, { twoProfiles: true, elevated: true });
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('radio', { name: /2026-12-01/ }).check();
    await page.getByRole('button', { name: 'Open backup' }).click();
    await expect(page.getByLabel('Put into').nth(0)).toHaveValue('C:\\Users\\Ann');
    await expect(page.getByLabel('Put into').nth(1)).toHaveValue('C:\\Users\\Ben');
  });

  test('settings that were not applied are reported as not applied, with the reason', async ({ page }) => {
    await openWithMockIpc(page, { settingsNotApplied: 'a setting changed before it could be applied' });
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('radio', { name: /2026-12-01/ }).check();
    await page.getByRole('button', { name: 'Open backup' }).click();
    await page.getByRole('button', { name: 'Start restore' }).click();
    await expect(page.getByText('Not applied. a setting changed before it could be applied')).toBeVisible();
    await expect(page.getByText('Already the same as on the old PC.')).toHaveCount(0);
  });

  test('a protected backup opens with its password and is put back with the defaults', async ({ page }) => {
    await openWithMockIpc(page);
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await expect(page.getByRole('radio', { name: /2026-12-14/ })).toBeChecked();
    await page.getByRole('button', { name: 'Open backup' }).click();
    await expect(page.getByRole('alert')).toContainText('needs its password');
    await page.getByRole('textbox', { name: 'Password' }).fill('wrong');
    await page.getByRole('button', { name: 'Open backup' }).click();
    await expect(page.getByRole('alert')).toContainText('not correct');
    await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
    await page.getByRole('button', { name: 'Open backup' }).click();

    await expect(page.getByRole('heading', { name: 'What should be put back?' })).toBeVisible();
    await expect(page.getByText('Backup of OLD-PC, made December 14, 2026.')).toBeVisible();
    await expect(page.getByLabel('Put into').first()).toHaveValue('C:\\Users\\Ann');
    await expect(page.getByLabel('Put into').nth(1)).toHaveValue('D:\\Projects');
    await expect(page.getByRole('radio', { name: /Keep the file on this PC/ })).toBeChecked();
    await page.getByRole('button', { name: 'Start restore' }).click();

    await expect(page.getByRole('heading', { name: 'The restore is complete' })).toBeVisible();
    await expect(page.getByText('48,100 files, 57.2 GB')).toBeVisible();
    await expect(page.getByText('111 files already on this PC')).toBeVisible();
    await expect(page.getByText('1 setting changed.')).toBeVisible();
    await expect(page.getByText('2 items were skipped when the backup was made')).toBeVisible();
    const reinstall = page.getByRole('group', { name: 'Applications to install again' });
    await expect(reinstall.getByText('Slack')).toBeVisible();
    await expect(reinstall.getByText('Mozilla Firefox')).toHaveCount(0);

    const { request } = await lastCall(page, 'wizard_start_restore');
    expect(request).toEqual({
      folder: 'E:\\Migrasoft Backup OLD-PC 2026-12-14',
      password: 'correct horse',
      targets: ['C:\\Users\\Ann', 'D:\\Projects'],
      replace_existing: false,
      replace_application_data: true,
      settings: true,
    });
  });

  test('the user can leave things out, send a folder elsewhere and replace existing files', async ({ page }) => {
    await openWithMockIpc(page);
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('radio', { name: /2026-12-01/ }).check();
    await expect(page.getByRole('textbox', { name: 'Password' })).toHaveCount(0);
    await page.getByRole('button', { name: 'Open backup' }).click();

    await page.getByRole('checkbox', { name: /Ann/ }).uncheck();
    await page.getByLabel('Put into').fill('D:\\Restored Projects');
    await page.getByRole('radio', { name: /Replace it with the one from the backup/ }).check();
    await expect(page.getByRole('checkbox', { name: /Always put application data back/ })).toBeChecked();
    await page.getByRole('checkbox', { name: /Always put application data back/ }).uncheck();
    await page.getByRole('checkbox', { name: /Apply Windows settings/ }).uncheck();
    await page.getByRole('button', { name: 'Start restore' }).click();
    await expect(page.getByRole('heading', { name: 'The restore is complete' })).toBeVisible();

    const { request } = await lastCall(page, 'wizard_start_restore');
    expect(request).toEqual({
      folder: 'E:\\Migrasoft Backup OLD-PC 2026-12-01',
      password: null,
      targets: [null, 'D:\\Restored Projects'],
      replace_existing: true,
      replace_application_data: false,
      settings: false,
    });
  });

  test('with nothing chosen the restore cannot start', async ({ page }) => {
    await openWithMockIpc(page);
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('radio', { name: /2026-12-01/ }).check();
    await page.getByRole('button', { name: 'Open backup' }).click();
    await page.getByRole('checkbox', { name: /Ann/ }).uncheck();
    await page.getByRole('checkbox', { name: /Projects/ }).uncheck();
    await page.getByRole('checkbox', { name: /Apply Windows settings/ }).uncheck();
    await expect(page.getByRole('button', { name: 'Start restore' })).toBeDisabled();
  });

  test('when no backup is found the folder can be entered by hand', async ({ page }) => {
    await openWithMockIpc(page, { noBackups: true });
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await expect(page.getByText('No backup was found at the top of a drive.')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Open backup' })).toBeDisabled();
    await page.getByLabel('Backup folder').fill('F:\\Old\\Migrasoft Backup OLD-PC 2026-11-30');
    await page.getByRole('button', { name: 'Open backup' }).click();
    await expect(page.getByRole('heading', { name: 'What should be put back?' })).toBeVisible();
    expect((await lastCall(page, 'wizard_open_backup')).folder).toBe('F:\\Old\\Migrasoft Backup OLD-PC 2026-11-30');
  });

  test('a failed restore says why and that it can be run again', async ({ page }) => {
    await openWithMockIpc(page, { outcome: 'failed' });
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('radio', { name: /2026-12-01/ }).check();
    await page.getByRole('button', { name: 'Open backup' }).click();
    await page.getByRole('button', { name: 'Start restore' }).click();
    await expect(page.getByRole('heading', { name: 'The restore did not finish' })).toBeVisible();
    await expect(page.getByText('You can run the restore again.')).toBeVisible();
  });
});

test('an application that keeps its settings in the registry is carried for them, and the new cables are named', async ({ page }) => {
  await openWithMockIpc(page);
  await page.getByRole('button', { name: 'Back up this PC' }).click();
  await next(page);
  const putty = page.getByRole('listitem').filter({ hasText: 'PuTTY release 0.81' });
  await expect(putty.getByText('settings in the registry')).toBeVisible();
  await expect(putty.getByText('Data carried')).toBeVisible();
  // Three of the four have something to carry; one is only listed to install again.
  await expect(page.getByText('4 applications · data found for 3')).toBeVisible();
  await next(page);
  await next(page);
  await page.getByRole('radio', { name: 'Another PC' }).check();
  await expect(page.getByText('An ordinary USB-C cable does not connect two PCs.')).toBeVisible();
});

test('a backup that may not fit on the drive it goes to is said, and the restore can still start', async ({ page }) => {
  await openWithMockIpc(page, { littleRoom: true });
  await page.getByRole('button', { name: 'Restore to this PC' }).click();
  await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
  await page.getByRole('button', { name: 'Open backup' }).click();
  const warning = page.getByText('This backup holds 57.3 GB in all. Drive C: has 18.6 GB free.');
  await expect(warning).toBeVisible();
  await expect(page.getByRole('button', { name: 'Start restore' })).toBeEnabled();
  // With the profile left out, nothing goes to drive C: and nothing needs saying.
  await page.getByRole('checkbox', { name: /Ann/ }).uncheck();
  await expect(warning).toHaveCount(0);
});

test('a backup that fits is put back without a warning about room', async ({ page }) => {
  await openWithMockIpc(page);
  await page.getByRole('button', { name: 'Restore to this PC' }).click();
  await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
  await page.getByRole('button', { name: 'Open backup' }).click();
  await expect(page.getByRole('heading', { name: 'What should be put back?' })).toBeVisible();
  await expect(page.getByText(/This backup holds/)).toHaveCount(0);
});

test('settings saved by another version are said to be there and not applied', async ({ page }) => {
  await openWithMockIpc(page, { settingsFromAnotherVersion: true });
  await page.getByRole('button', { name: 'Restore to this PC' }).click();
  await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
  await page.getByRole('button', { name: 'Open backup' }).click();
  await expect(page.getByText(
    'The Windows settings in this backup cannot be applied: they were saved by another version of Migrasoft.',
  )).toBeVisible();
  await expect(page.getByRole('checkbox', { name: /Apply Windows settings/ })).toHaveCount(0);
  await expect(page.getByText('No Windows settings.')).toHaveCount(0);
});

test('each place to put something back has a name of its own', async ({ page }) => {
  await openWithMockIpc(page);
  await page.getByRole('button', { name: 'Restore to this PC' }).click();
  await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
  await page.getByRole('button', { name: 'Open backup' }).click();
  await expect(page.getByRole('combobox', { name: 'Put into Ann' })).toBeVisible();
  await expect(page.getByRole('textbox', { name: 'Put into Projects' })).toHaveValue('D:\\Projects');
});

test('a backup made without an application\'s registry settings says which', async ({ page }) => {
  await openWithMockIpc(page, { registryLeftOut: true });
  await toDestination(page);
  await page.getByRole('radio', { name: /SANDISK/ }).check();
  await page.getByLabel('Password', { exact: true }).fill('correct horse');
  await page.getByLabel('Password again').fill('correct horse');
  await page.getByRole('button', { name: 'Start backup' }).click();
  await expect(page.getByRole('heading', { name: 'The backup is complete' })).toBeVisible();
  await expect(page.getByText(
    'Not in the backup: the registry settings in SimonTatham\\PuTTY could not be read when it was made.',
  )).toBeVisible();
});

test.describe('the report of a backup', () => {
  const backUp = async (page: Page) => {
    await toDestination(page);
    await page.getByRole('radio', { name: /SANDISK/ }).check();
    await page.getByLabel('Password', { exact: true }).fill('correct horse');
    await page.getByLabel('Password again').fill('correct horse');
    await page.getByRole('button', { name: 'Start backup' }).click();
    await expect(page.getByRole('heading', { name: 'The backup is complete' })).toBeVisible();
  };
  const savedReports = (page: Page) => page.evaluate(() =>
    (window as any).__calls.filter((call: { cmd: string }) => call.cmd === 'wizard_save_report').length);

  test('is saved on the desktop once, with everything the screen says', async ({ page }) => {
    await openWithMockIpc(page, { registryLeftOut: true });
    await backUp(page);
    await expect(page.getByText('Saved as C:\\Users\\Ann\\Desktop\\Migrasoft backup report.txt')).toBeVisible();
    expect(await savedReports(page)).toBe(1);
    const lines: string[] = (await lastCall(page, 'wizard_save_report')).report.split('\n');
    // The second line is the day the backup was made.
    expect(lines[1]).toMatch(/^[A-Z][a-z]+ \d{1,2}, \d{4}$/);
    expect([lines[0], ...lines.slice(2)]).toEqual([
      'Migrasoft backup report',
      '',
      'Saved to: E:\\Migrasoft Backup OLD-PC 2026-12-14',
      'Carried: 48,213 files in 3,120 folders, 57.3 GB',
      'Protection: Encrypted with your password',
      'Checked: Read back from the drive and found whole.',
      'Files in use: Not read from a Windows snapshot (Migrasoft was not started as administrator). A file that was open in another program is in the skipped list below.',
      'Application settings: Not in the backup: the registry settings in SimonTatham\\PuTTY could not be read when it was made.',
      '',
      '2 items were skipped',
      '- Ann\\Documents\\budget.xlsx: The process cannot access the file because it is being used by another process.',
      '- Ann\\OneDrive\\Photos\\2019.zip: an online-only file (not downloaded)',
      '',
    ]);
  });

  test('of one sent to another PC says where it went, and nothing about a drive', async ({ page }) => {
    await openWithMockIpc(page);
    await toDestination(page);
    await page.getByRole('radio', { name: 'Another PC' }).check();
    await page.getByLabel('Code shown on the new PC').fill('4821 7736');
    await page.getByRole('button', { name: 'Start sending' }).click();
    await expect(page.getByRole('heading', { name: 'Everything was sent' })).toBeVisible();
    await expect(page.getByText('Saved as C:\\Users\\Ann\\Desktop\\Migrasoft backup report.txt')).toBeVisible();
    const report: string = (await lastCall(page, 'wizard_save_report')).report;
    expect(report).toContain('Sent to: 192.168.1.20\nCarried: 48,213 files in 3,120 folders, 57.3 GB\nFiles in use: ');
    expect(report).not.toMatch(/Saved to|Protection|Checked/);
  });

  test('that cannot be saved says so and why', async ({ page }) => {
    await openWithMockIpc(page, { reportNotSaved: true });
    await backUp(page);
    await expect(page.getByRole('alert')).toHaveText('This report could not be saved on your desktop. Access is denied.');
  });

  test('is not written for a backup that was stopped or did not finish', async ({ page }) => {
    await openWithMockIpc(page, { outcome: 'failed' });
    await toDestination(page);
    await page.getByRole('radio', { name: /SANDISK/ }).check();
    await page.getByRole('checkbox', { name: /Protect the backup with a password/ }).uncheck();
    await page.getByRole('button', { name: 'Start backup' }).click();
    await expect(page.getByRole('heading', { name: 'The backup did not finish' })).toBeVisible();
    expect(await savedReports(page)).toBe(0);
  });
});

test.describe('the log', () => {
  const failedRestore = async (page: Page) => {
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
    await page.getByRole('button', { name: 'Open backup' }).click();
    await page.getByRole('button', { name: 'Start restore' }).click();
  };

  test('is named when a restore fails', async ({ page }) => {
    await openWithMockIpc(page, { outcome: 'failed' });
    await failedRestore(page);
    await expect(page.getByRole('heading', { name: 'The restore did not finish' })).toBeVisible();
    await expect(page.getByText(/^A log of what Migrasoft did was saved as C:.*Migrasoft\.log$/)).toBeVisible();
  });

  test('is not named when the user stopped the job', async ({ page }) => {
    await openWithMockIpc(page, { outcome: 'cancelled' });
    await failedRestore(page);
    await expect(page.getByRole('heading', { name: 'The restore was stopped' })).toBeVisible();
    await expect(page.getByText(/A log of what Migrasoft did/)).toHaveCount(0);
  });

  test('is not named when the app could not start one', async ({ page }) => {
    await openWithMockIpc(page, { outcome: 'failed', noLog: true });
    await failedRestore(page);
    await expect(page.getByRole('heading', { name: 'The restore did not finish' })).toBeVisible();
    await expect(page.getByRole('alert')).toContainText('not enough space');
    await expect(page.getByText(/A log of what Migrasoft did/)).toHaveCount(0);
  });
});

test.describe('the Windows folder picker', () => {
  test('Browse adds the folder chosen to the backup', async ({ page }) => {
    await openWithMockIpc(page);
    await page.getByRole('button', { name: 'Back up this PC' }).click();
    await page.getByRole('button', { name: 'Browse for a folder to back up' }).click();
    await expect(page.getByRole('button', { name: 'Remove D:\\Photos' })).toBeVisible();
    // Chosen a second time, it is still there once.
    await page.getByRole('button', { name: 'Browse for a folder to back up' }).click();
    await expect(page.getByRole('button', { name: 'Remove D:\\Photos' })).toHaveCount(1);
  });

  test('cancelling the folder picker changes nothing', async ({ page }) => {
    await openWithMockIpc(page, { picked: null });
    await page.getByRole('button', { name: 'Back up this PC' }).click();
    await page.getByRole('button', { name: 'Browse for a folder to back up' }).click();
    await expect(page.getByRole('button', { name: 'Browse for a folder to back up' })).toBeEnabled();
    await expect(page.getByRole('button', { name: /^Remove / })).toHaveCount(0);
  });

  test('Browse chooses the backup to open and where a folder is put back', async ({ page }) => {
    const picked = 'F:\\Old\\Migrasoft Backup OLD-PC 2026-11-30';
    await openWithMockIpc(page, { picked });
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('button', { name: 'Browse for the backup' }).click();
    await expect(page.getByLabel('Backup folder')).toHaveValue(picked);
    await page.getByRole('button', { name: 'Open backup' }).click();
    expect((await lastCall(page, 'wizard_open_backup')).folder).toBe(picked);

    // A profile goes into a profile of this PC, so only the folder can be browsed for.
    await expect(page.getByRole('button', { name: /^Browse for/ })).toHaveCount(1);
    await page.getByRole('button', { name: 'Browse for where to put Projects' }).click();
    await expect(page.getByLabel('Put into').nth(1)).toHaveValue(picked);
  });
});

test.describe('the report of a restore', () => {
  const restore = async (page: Page) => {
    await page.getByRole('button', { name: 'Restore to this PC' }).click();
    await page.getByRole('textbox', { name: 'Password' }).fill('correct horse');
    await page.getByRole('button', { name: 'Open backup' }).click();
    await page.getByRole('button', { name: 'Start restore' }).click();
    await expect(page.getByRole('heading', { name: 'The restore is complete' })).toBeVisible();
  };

  test('is saved on the desktop once, with everything the screen says', async ({ page }) => {
    await openWithMockIpc(page);
    await restore(page);
    await expect(page.getByText('Saved as C:\\Users\\Ann\\Desktop\\Migrasoft restore report.txt')).toBeVisible();
    const saves = await page.evaluate(() =>
      (window as any).__calls.filter((call: { cmd: string }) => call.cmd === 'wizard_save_report').length);
    expect(saves).toBe(1);
    const lines: string[] = (await lastCall(page, 'wizard_save_report')).report.split('\n');
    // The second line is the day the restore was made.
    expect(lines[1]).toMatch(/^[A-Z][a-z]+ \d{1,2}, \d{4}$/);
    expect([lines[0], ...lines.slice(2)]).toEqual([
      'Migrasoft restore report',
      '',
      'Backup of OLD-PC, made December 14, 2026.',
      '',
      'Restored: 48,100 files, 57.2 GB',
      'Left as they were: 111 files already on this PC',
      'Windows settings: 1 setting changed. Some take effect after you sign out.',
      'Application settings: 42 registry values put back. 3 values already here were kept.',
      '',
      'Applications to install again',
      '- Slack 4.41 (data in the backup)',
      '- Contoso Accounting 9.2 (no data in the backup)',
      '',
      'Settings to set by hand',
      '- Start layout (old PC: 2)',
      '',
      '1 item was not restored',
      '- Ann\\Desktop\\notes.txt: Access is denied.',
      '',
      '2 items were skipped when the backup was made, so they are not in it.',
      '',
    ]);
  });

  test('says when registry settings or the desktop picture were not put back, and why', async ({ page }) => {
    await openWithMockIpc(page, { settingsNotMine: true, pictureNotSet: true });
    await restore(page);
    await expect(page.getByText('Not set. The file is not a picture.')).toBeVisible();
    await expect(page.getByText(
      'Registry settings not put back. They belong with a profile from the old PC that was not put into yours.',
    )).toBeVisible();
    const report: string = (await lastCall(page, 'wizard_save_report')).report;
    expect(report).toContain('Desktop picture: Not set. The file is not a picture.');
    expect(report).toContain('Application settings: Registry settings not put back.');
  });

  test('says what was written, not what the backup held, when values were kept or failed', async ({ page }) => {
    await openWithMockIpc(page, { registryAllKept: true });
    await restore(page);
    await expect(page.getByText(
      'No registry value was put back. 45 values already here were kept. 2 values could not be written.',
    )).toBeVisible();
  });

  test('lists the settings to check when applying them stopped part-way', async ({ page }) => {
    await openWithMockIpc(page, { settingsStopped: true });
    await restore(page);
    await expect(page.getByText(/Stopped part-way: some settings may have changed and others not\./)).toBeVisible();
    const toCheck = page.getByRole('group').filter({ hasText: '2 settings to check' });
    await expect(toCheck.getByText('Short date format')).toBeVisible();
    await expect(toCheck.getByText('This PC had: M/d/yyyy · Old PC: dd/MM/yyyy')).toBeVisible();
    const report: string = (await lastCall(page, 'wizard_save_report')).report;
    expect(report).toContain('Settings to check\n- Light app theme (this PC had: 1, old PC: 0)\n- Short date format (this PC had: M/d/yyyy, old PC: dd/MM/yyyy)');
  });

  test('that cannot be saved says so and why', async ({ page }) => {
    await openWithMockIpc(page, { reportNotSaved: true });
    await restore(page);
    await expect(page.getByRole('alert')).toHaveText('This report could not be saved on your desktop. Access is denied.');
  });
});

/** What a window of this size does to the screen it shows. */
async function layout(page: Page) {
  return page.evaluate(() => {
    const scrolls = (el: Element) => ['auto', 'scroll'].includes(getComputedStyle(el).overflowY);
    // Content that is taller than its box and has no scroll bar is drawn over
    // whatever comes next.
    const spilling: string[] = [];
    for (const el of document.querySelectorAll('main *')) {
      if (getComputedStyle(el).display === 'inline' || el.clientHeight === 0) continue;
      if (el.closest('.visually-hidden')) continue;
      let scrolled = false;
      for (let at: Element | null = el; at; at = at.parentElement) scrolled ||= scrolls(at);
      if (!scrolled && el.scrollHeight > el.clientHeight + 1) spilling.push(`${el.tagName}.${el.className}`);
    }
    const root = document.documentElement;
    const body = document.querySelector('.step-body');
    const buttons = [...document.querySelectorAll('.step-actions button')].map(b => b.getBoundingClientRect());
    return {
      spilling,
      windowScrolls: root.scrollHeight > root.clientHeight || root.scrollWidth > root.clientWidth,
      bodyScrolls: body ? body.scrollHeight > body.clientHeight : false,
      buttonsInside: buttons.every(b => b.top >= 0 && b.bottom <= innerHeight && b.right <= innerWidth),
    };
  });
}

for (const { name } of screens) {
  test(`${name} fits the window without scrolling, and in a smaller one nothing is cut off`, async ({ page }) => {
    await openScreen(page, name);
    // The default size, and the smallest at which the page is promised not to scroll.
    for (const size of [{ width: 1280, height: 800 }, { width: 1120, height: 720 }]) {
      await page.setViewportSize(size);
      expect(await layout(page), `${size.width}x${size.height}`).toEqual({ spilling: [], windowScrolls: false, bodyScrolls: false, buttonsInside: true });
    }
    // The same in a wider typeface. The tests also run on Linux, whose fonts
    // are wider, and a screen with no room to spare would scroll there.
    await page.addStyleTag({ content: ':root { --font: Verdana, "DejaVu Sans", sans-serif; }' });
    expect(await layout(page), 'wider font').toEqual({ spilling: [], windowScrolls: false, bodyScrolls: false, buttonsInside: true });
    // The smallest window the app allows, for a laptop screen that has no room
    // for more. A step may scroll here, but its buttons stay in sight and
    // nothing is drawn over anything else.
    await page.setViewportSize({ width: 960, height: 600 });
    expect(await layout(page)).toMatchObject({ spilling: [], windowScrolls: false, buttonsInside: true });
  });
}

test('a job still running when the window opens is stopped before anything else is offered', async ({ page }) => {
  await openWithMockIpc(page, { alreadyRunning: true });
  await expect(page.getByRole('heading', { name: 'A backup or restore is still running' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Back up this PC' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Stop it and start again' }).click();
  await expect(page.getByRole('heading', { name: 'Move to a new PC' })).toBeVisible();
  expect(await lastCall(page, 'wizard_cancel')).toBeDefined();
});
