import type {Page} from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';

/** WCAG 2.1 A and AA findings for the current page state, one readable line per violated rule. */
export async function accessibilityViolations(page:Page){
  const {violations}=await new AxeBuilder({page}).withTags(['wcag2a','wcag2aa','wcag21a','wcag21aa']).analyze();
  return violations.map(v=>`${v.id} (${v.impact}): ${v.nodes.length} node(s), for example ${v.nodes[0].target.join(' ')}`);
}
