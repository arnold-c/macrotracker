/** User-editable colour schemes. Each scheme sets the base colour tokens
 * from app.css; softer shades (tints, focus rings, status backgrounds) are
 * derived from them in CSS, so every scheme stays internally consistent. */

export type SchemeBase = 'light' | 'dark';

export const colourGroups = [
  {
    label: 'Surfaces and text',
    tokens: [
      { key: 'bg', label: 'Page background' },
      { key: 'surface', label: 'Cards' },
      { key: 'surface-2', label: 'Subtle fill' },
      { key: 'surface-3', label: 'Stronger fill' },
      { key: 'raised', label: 'Menus and popovers' },
      { key: 'ink', label: 'Text' },
      { key: 'ink-soft', label: 'Secondary text' },
      { key: 'ink-faint', label: 'Faint text' },
      { key: 'hairline', label: 'Borders' },
      { key: 'hairline-strong', label: 'Strong borders' },
    ],
  },
  {
    label: 'Accent',
    tokens: [
      { key: 'accent', label: 'Accent' },
      { key: 'accent-hover', label: 'Accent hover' },
      { key: 'accent-ink', label: 'Accent text' },
      { key: 'on-accent', label: 'Text on accent' },
    ],
  },
  {
    label: 'Status',
    tokens: [
      { key: 'danger', label: 'Danger' },
      { key: 'warning', label: 'Warning' },
      { key: 'info', label: 'Information' },
    ],
  },
  {
    label: 'Macros',
    tokens: [
      { key: 'macro-protein', label: 'Protein' },
      { key: 'macro-carbs', label: 'Carbohydrate' },
      { key: 'macro-fat', label: 'Fat' },
    ],
  },
  {
    label: 'Calories against target',
    tokens: [
      { key: 'tone-deficit', label: 'Well under' },
      { key: 'tone-on-target', label: 'On target' },
      { key: 'tone-mild-surplus', label: 'Slightly over' },
      { key: 'tone-surplus', label: 'Well over' },
    ],
  },
  {
    label: 'Charts',
    tokens: [
      { key: 'chart-weight', label: 'Weight trend' },
      { key: 'chart-scale', label: 'Scale weight' },
      { key: 'chart-expenditure', label: 'Expenditure' },
      { key: 'chart-intake', label: 'Logged calories' },
      { key: 'chart-balance', label: 'Calorie balance' },
      { key: 'chart-reference', label: 'Reference data' },
    ],
  },
] as const;

export type ColourToken =
  (typeof colourGroups)[number]['tokens'][number]['key'];
export const colourTokens: ColourToken[] = colourGroups.flatMap((group) =>
  group.tokens.map((token) => token.key),
);
export type Colours = Record<ColourToken, string>;

export interface ColourScheme {
  id: string;
  name: string;
  base: SchemeBase;
  colours: Colours;
}

/** The built-in palettes; app.css declares the same values. */
export const builtInSchemes: Record<SchemeBase, ColourScheme> = {
  light: {
    id: 'default-light',
    name: 'Default light',
    base: 'light',
    colours: {
      bg: '#f3f4f7',
      surface: '#ffffff',
      'surface-2': '#eef0f4',
      'surface-3': '#e2e5eb',
      raised: '#ffffff',
      ink: '#10131a',
      'ink-soft': '#5d6472',
      'ink-faint': '#8a909c',
      hairline: '#e5e7ec',
      'hairline-strong': '#d0d4dc',
      accent: '#c2410c',
      'accent-hover': '#9a3412',
      'accent-ink': '#9a3412',
      'on-accent': '#ffffff',
      danger: '#e03e45',
      warning: '#e08a00',
      info: '#1f7ae0',
      'macro-protein': '#e5484d',
      'macro-carbs': '#d9a400',
      'macro-fat': '#12a594',
      'tone-deficit': '#2f7de1',
      'tone-on-target': '#18a058',
      'tone-mild-surplus': '#d99a00',
      'tone-surplus': '#e5484d',
      'chart-weight': '#16a34a',
      'chart-scale': '#8b93a7',
      'chart-expenditure': '#f2711c',
      'chart-intake': '#a855f7',
      'chart-balance': '#1f8fe0',
      'chart-reference': '#5a7fa6',
    },
  },
  dark: {
    id: 'default-dark',
    name: 'Default dark',
    base: 'dark',
    colours: {
      bg: '#0a0b0f',
      surface: '#14161c',
      'surface-2': '#1c1f27',
      'surface-3': '#282c36',
      raised: '#2a2f3a',
      ink: '#eceef3',
      'ink-soft': '#9ca3b0',
      'ink-faint': '#6c7380',
      hairline: '#242832',
      'hairline-strong': '#363b47',
      accent: '#e8651c',
      'accent-hover': '#f27a33',
      'accent-ink': '#ff9a5c',
      'on-accent': '#1a0c03',
      danger: '#ff5c63',
      warning: '#ffb224',
      info: '#4ea4ff',
      'macro-protein': '#ff6b70',
      'macro-carbs': '#ffd43b',
      'macro-fat': '#2ed3b7',
      'tone-deficit': '#4ea4ff',
      'tone-on-target': '#3dd68c',
      'tone-mild-surplus': '#ffbf3c',
      'tone-surplus': '#ff6b70',
      'chart-weight': '#4ade80',
      'chart-scale': '#737b8c',
      'chart-expenditure': '#ff8a3d',
      'chart-intake': '#c58cff',
      'chart-balance': '#4ea4ff',
      'chart-reference': '#7ea3cc',
    },
  },
};

/** Custom schemes plus which scheme each mode uses. */
export interface SchemeState {
  custom: ColourScheme[];
  selected: Record<SchemeBase, string>;
}

export const emptySchemeState = (): SchemeState => ({
  custom: [],
  selected: {
    light: builtInSchemes.light.id,
    dark: builtInSchemes.dark.id,
  },
});

const hex = /^#[0-9a-f]{6}$/i;

/** A typed hex code as `#rrggbb`: the `#` is optional and `#rgb` expands.
 * Null while the text is not (yet) a whole colour. */
export function normaliseHex(text: string): string | null {
  const digits = text.trim().replace(/^#/, '').toLowerCase();
  if (/^[0-9a-f]{6}$/.test(digits)) return `#${digits}`;
  if (/^[0-9a-f]{3}$/.test(digits))
    return `#${[...digits].map((digit) => digit + digit).join('')}`;
  return null;
}
const isBase = (value: unknown): value is SchemeBase =>
  value === 'light' || value === 'dark';
const isBuiltIn = (id: string) =>
  id === builtInSchemes.light.id || id === builtInSchemes.dark.id;

/** Colours from untrusted storage; missing or invalid ones fall back to the
 * base palette so older saves keep working as tokens are added. */
function parseColours(value: unknown, base: SchemeBase): Colours {
  const source = (value && typeof value === 'object' ? value : {}) as Record<
    string,
    unknown
  >;
  return Object.fromEntries(
    colourTokens.map((token) => {
      const colour = source[token];
      return [
        token,
        typeof colour === 'string' && hex.test(colour)
          ? colour.toLowerCase()
          : builtInSchemes[base].colours[token],
      ];
    }),
  ) as Colours;
}

function parseScheme(value: unknown): ColourScheme | null {
  if (!value || typeof value !== 'object') return null;
  const { id, name, base, colours } = value as Record<string, unknown>;
  if (typeof id !== 'string' || !id || isBuiltIn(id) || !isBase(base))
    return null;
  return {
    id,
    name: typeof name === 'string' && name.trim() ? name : 'Custom scheme',
    base,
    colours: parseColours(colours, base),
  };
}

export function parseSchemeState(json: string | null): SchemeState {
  const state = emptySchemeState();
  if (!json) return state;
  let raw: unknown;
  try {
    raw = JSON.parse(json);
  } catch {
    return state;
  }
  if (!raw || typeof raw !== 'object') return state;
  const { custom, selected } = raw as Record<string, unknown>;
  const ids = new Set<string>();
  state.custom = (Array.isArray(custom) ? custom : [])
    .map(parseScheme)
    .filter((scheme): scheme is ColourScheme => {
      if (!scheme || ids.has(scheme.id)) return false;
      ids.add(scheme.id);
      return true;
    });
  const chosen = (selected ?? {}) as Record<string, unknown>;
  for (const base of ['light', 'dark'] as const) {
    const id = chosen[base];
    if (typeof id === 'string' && schemeById(state, id)?.base === base)
      state.selected[base] = id;
  }
  return state;
}

export const allSchemes = (state: SchemeState): ColourScheme[] => [
  builtInSchemes.light,
  builtInSchemes.dark,
  ...state.custom,
];

export const schemeById = (state: SchemeState, id: string) =>
  allSchemes(state).find((scheme) => scheme.id === id);

/** The scheme a mode uses, falling back to the built-in one. */
export const activeScheme = (
  state: SchemeState,
  base: SchemeBase,
): ColourScheme => {
  const scheme = schemeById(state, state.selected[base]);
  return scheme?.base === base ? scheme : builtInSchemes[base];
};

export const isCustom = (scheme: ColourScheme) => !isBuiltIn(scheme.id);

/** CSS custom properties to set inline; empty for built-in schemes, whose
 * colours already live in app.css. */
export const schemeOverrides = (
  scheme: ColourScheme,
): Record<string, string> =>
  isCustom(scheme)
    ? Object.fromEntries(
        colourTokens.map((token) => [`--${token}`, scheme.colours[token]]),
      )
    : {};

const copyName = (name: string, taken: string[]) => {
  const stem = `${name} copy`;
  let candidate = stem;
  for (let n = 2; taken.includes(candidate); n += 1) candidate = `${stem} ${n}`;
  return candidate;
};

/** Add an editable copy of a scheme and use it for its mode. */
export function duplicateScheme(
  state: SchemeState,
  source: ColourScheme,
  id: string,
): SchemeState {
  const copy: ColourScheme = {
    id,
    name: copyName(
      source.name,
      allSchemes(state).map((scheme) => scheme.name),
    ),
    base: source.base,
    colours: { ...source.colours },
  };
  return {
    custom: [...state.custom, copy],
    selected: { ...state.selected, [copy.base]: copy.id },
  };
}

export function updateScheme(
  state: SchemeState,
  id: string,
  change: { name?: string; colour?: [ColourToken, string] },
): SchemeState {
  return {
    ...state,
    custom: state.custom.map((scheme) =>
      scheme.id !== id
        ? scheme
        : {
            ...scheme,
            name: change.name ?? scheme.name,
            colours: change.colour
              ? { ...scheme.colours, [change.colour[0]]: change.colour[1] }
              : scheme.colours,
          },
    ),
  };
}

/** Remove a custom scheme; a mode that used it returns to the built-in one. */
export function deleteScheme(state: SchemeState, id: string): SchemeState {
  const selected = { ...state.selected };
  for (const base of ['light', 'dark'] as const)
    if (selected[base] === id) selected[base] = builtInSchemes[base].id;
  return {
    custom: state.custom.filter((scheme) => scheme.id !== id),
    selected,
  };
}

export function selectScheme(
  state: SchemeState,
  base: SchemeBase,
  id: string,
): SchemeState {
  return schemeById(state, id)?.base === base
    ? { ...state, selected: { ...state.selected, [base]: id } }
    : state;
}
