import {test,expect} from '@playwright/test';
import {accessibilityViolations} from './axe';
import {openWithMockIpc} from './mock-ipc';

// Automated WCAG 2.1 A and AA checks for every operation tab in both colour schemes, with mocked native IPC.
// workflows.spec.ts runs the same check after each workflow, which covers result and error states.
// Axe finds only part of the possible problems; it does not replace a manual keyboard and screen-reader review.
const tabs=['Back up','Restore / verify','App inventory','Peer transfer'] as const;
for(const scheme of ['light','dark'] as const){
  for(const tab of tabs){
    test(`accessibility ${scheme}: ${tab}`,async({page})=>{
      await page.setViewportSize({width:1000,height:740});
      await page.emulateMedia({colorScheme:scheme});
      await openWithMockIpc(page);
      await page.getByRole('navigation',{name:'Operation'}).getByRole('button',{name:tab}).click();
      expect(await accessibilityViolations(page)).toEqual([]);
    });
  }
}
