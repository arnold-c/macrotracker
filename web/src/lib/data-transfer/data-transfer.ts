export type Choice = 'keep' | 'replace';
export interface TableStats {
  new: number;
  identical: number;
  replaced: number;
  kept: number;
  skipped: number;
}
export interface Conflict {
  id: string;
  table: string;
  label: string;
  replaceable: boolean;
  differing: string[];
  existing: Record<string, unknown>;
  incoming: Record<string, unknown>;
}
export interface RestoreReport {
  tables: Record<string, TableStats>;
  conflicts: Conflict[];
  conflict_total: number;
  unresolved: number;
}
export const importCategories = [
  { id: 'diary', label: 'Diary entries and day completeness' },
  { id: 'library', label: 'Library foods, recipes and favourites' },
  { id: 'weights', label: 'Weigh-ins' },
  { id: 'programs', label: 'Goals & Programs, saved check-in targets' },
  { id: 'profile', label: 'Profile' },
  { id: 'preferences', label: 'Preferences' },
] as const;
export type ImportCategory = (typeof importCategories)[number]['id'];
