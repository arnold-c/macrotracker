import { expect, it } from 'vitest';
import { render } from 'svelte/server';
import RestoreReview from './RestoreReview.svelte';
import PersonalDataImport from './PersonalDataImport.svelte';
import type { RestoreReport } from './data-transfer';

const report: RestoreReport = {
  tables: {
    weigh_ins: { new: 1, identical: 1, kept: 1, replaced: 0, skipped: 0 },
  },
  conflict_total: 1,
  unresolved: 1,
  conflicts: [
    {
      id: 'weigh_ins:0',
      table: 'weigh_ins',
      label: 'Weight',
      replaceable: true,
      differing: ['kg'],
      existing: { kg: 80 },
      incoming: { kg: 70 },
    },
  ],
};
const callbacks = { onconfirm: () => {}, oncancel: () => {} };
it('flags differing duplicates for review and blocks import until a choice is made', () => {
  const { body } = render(RestoreReview, {
    props: { report, action: 'Import', ...callbacks },
  });
  expect(body).toContain('Review required');
  expect(body).toContain('1 conflicts still need a decision');
  expect(body).toMatch(/disabled[^>]*>Import/);
  expect(body).toContain('Use incoming');
});
it('allows explicit keep/replace decisions without clearing a category', () => {
  const { body } = render(RestoreReview, {
    props: { report, action: 'Import', defaultChoice: 'replace', ...callbacks },
  });
  expect(body).not.toContain('conflicts still need a decision');
  expect(body).not.toMatch(/disabled[^>]*>Import/);
  expect(body.replace(/\s+/g, ' ')).toContain(
    'Nothing is deleted merely because it is absent',
  );
});
it('offers separate selective categories and does not default to replacing profile/preferences', () => {
  const { body } = render(PersonalDataImport);
  expect(body).toContain('Goals &amp; Programs');
  expect(body).toContain('Required food/portion/recipe dependencies');
  expect(body).toMatch(/value="profile"[^>]*>/);
  expect(body).not.toMatch(/value="profile"[^>]*checked/);
  expect(body).not.toMatch(/value="preferences"[^>]*checked/);
});
