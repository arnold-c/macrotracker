import { expect, it } from 'vitest';
import { activeSection } from './navigation';

it('marks the current main section, including its report and program pages', () => {
  expect(activeSection('/diary')).toBe('diary');
  for (const path of [
    '/',
    '/progress',
    '/weight',
    '/expenditure',
    '/balance',
    '/macros',
  ]) {
    expect(activeSection(path)).toBe('progress');
  }
  for (const path of ['/goals', '/programs', '/programs/123']) {
    expect(activeSection(path)).toBe('goals');
  }
  for (const path of ['/library', '/library/foods']) {
    expect(activeSection(path)).toBe('library');
  }
});

it('leaves all sections inactive during search, add-item flows and settings', () => {
  for (const path of [
    '/foods',
    '/scan',
    '/describe',
    '/custom-food',
    '/recipe',
    '/weight/new',
    '/settings',
    '/settings/ai',
    '/import',
  ]) {
    expect(activeSection(path)).toBeNull();
  }
});

it('does not mistake a similar route prefix for a section', () => {
  for (const path of ['/progressive', '/programs-extra', '/library-other']) {
    expect(activeSection(path)).toBeNull();
  }
});
