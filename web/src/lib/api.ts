export interface Nutrient {
  key: string;
  amount: number;
}
export interface DiaryEntry {
  id: string;
  food_id: string;
  food_name: string;
  is_recipe?: boolean;
  recipe_modified?: boolean;
  can_share?: boolean;
  brand: string | null;
  portion_id: string;
  portion_name: string;
  quantity: number;
  grams: number;
  eaten_at: string;
  local_date: string;
  time_zone: string;
  nutrients: Nutrient[];
}
export interface TodaySummary {
  date: string;
  diary: {
    entry_count: number;
    logged: boolean;
    incomplete: boolean;
    nutrients: Nutrient[];
  };
  target: {
    calories: number;
    protein_g: number;
    fat_g: number;
    carbohydrate_g: number;
  } | null;
  trend_kg: number | null;
}

export class ApiError extends Error {
  constructor(
    public status: number,
    public details: unknown = null,
  ) {
    const message =
      typeof details === 'string' && details.trim()
        ? details.trim()
        : details &&
            typeof details === 'object' &&
            'message' in details &&
            typeof details.message === 'string' &&
            details.message.trim()
          ? details.message
          : `Request failed (${status})`;
    super(message);
    this.name = 'ApiError';
  }
}

async function failure(response: Response): Promise<ApiError> {
  let details: unknown = null;
  try {
    const body = await response.text();
    try {
      details = JSON.parse(body);
    } catch {
      // Import validation uses text/plain; never expose a proxy's HTML error page.
      if (
        response.headers.get('content-type')?.split(';')[0].trim() ===
        'text/plain'
      )
        details = body;
    }
  } catch {
    /* Preserve HTTP status/authentication handling if the body cannot be read. */
  }
  const error = new ApiError(response.status, details);
  const passwordRequired =
    details &&
    typeof details === 'object' &&
    'code' in details &&
    details.code === 'password_change_required';
  if (
    typeof window !== 'undefined' &&
    (response.status === 401 || passwordRequired)
  ) {
    window.dispatchEvent(new Event('tracker-auth-required'));
  }
  return error;
}

/** JSON request fields only; callers retain method, credentials and errors.
 * FormData must be passed directly, never through this helper. */
export function json(body: unknown): Pick<RequestInit, 'headers' | 'body'> {
  return {
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(body),
  };
}

export async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(`/api/v1${path}`, {
    ...init,
    credentials: 'same-origin',
    cache: 'no-store',
  });
  if (!response.ok) throw await failure(response);
  return response.status === 204
    ? (undefined as T)
    : (response.json() as Promise<T>);
}

export async function apiOptional<T>(path: string): Promise<T | null> {
  const response = await fetch(`/api/v1${path}`, {
    credentials: 'same-origin',
    cache: 'no-store',
  });
  if (response.status === 404) return null;
  if (!response.ok) throw await failure(response);
  return response.json() as Promise<T>;
}

export function amount(nutrients: Nutrient[], key: string): number | undefined {
  return nutrients.find((nutrient) => nutrient.key === key)?.amount;
}

/** Read the device zone at use time so runtime zone changes are respected. */
export function deviceTimeZone(): string {
  return Intl.DateTimeFormat().resolvedOptions().timeZone;
}

/** YYYY-MM-DD in the phone's zone; never derive it from UTC ISO text. */
export function localDay(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0');
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

/** Keep historical calculation dates explicit; default reads the phone at use time. */
export function reportQuery(
  values: Record<string, string> = {},
  today = localDay(new Date()),
): string {
  return '?' + new URLSearchParams({ ...values, today }).toString();
}

export function moveDay(day: string, days: number): string {
  const [year, month, date] = day.split('-').map(Number);
  return localDay(new Date(year, month - 1, date + days));
}
