import { api } from '../api';
export interface FoodUsage {
  eaten_at: string;
  local_date: string;
  time_zone: string;
  portion_id: string;
  portion_name: string;
  quantity: number;
  grams: number;
}
type Waiter = {
  resolve: (usage: FoodUsage | null) => void;
  reject: (error: unknown) => void;
};
let pending = new Map<string, Waiter[]>();

/** Batch visible foods into one request; do not cache across diary edits. */
export function foodUsage(id: string): Promise<FoodUsage | null> {
  return new Promise((resolve, reject) => {
    const scheduled = pending.size > 0;
    pending.set(id, [...(pending.get(id) ?? []), { resolve, reject }]);
    if (!scheduled) queueMicrotask(() => void flush());
  });
}
async function flush() {
  const batch = pending;
  pending = new Map();
  const ids = [...batch.keys()];
  for (let index = 0; index < ids.length; index += 100) {
    const chunk = ids.slice(index, index + 100);
    try {
      const usage = await api<Record<string, FoodUsage | null>>(
        `/foods/usage?ids=${encodeURIComponent(chunk.join(','))}`,
      );
      for (const id of chunk)
        batch.get(id)!.forEach((waiter) => waiter.resolve(usage[id] ?? null));
    } catch (error) {
      for (const id of chunk)
        batch.get(id)!.forEach((waiter) => waiter.reject(error));
    }
  }
}
export function usageLabel(usage: FoodUsage | null): string {
  if (!usage) return 'Never logged';
  const time = new Date(usage.eaten_at).toLocaleTimeString([], {
    hour: 'numeric',
    minute: '2-digit',
    timeZone: usage.time_zone,
  });
  const quantity = Number(usage.quantity.toFixed(3));
  const amount =
    usage.portion_id === '1g'
      ? `${quantity} g`
      : usage.portion_id === '1oz'
        ? `${quantity} oz`
        : usage.portion_id === '100g'
          ? `${Number(usage.grams.toFixed(3))} g`
          : /^1(?:\.0+)?\s*ml$/i.test(usage.portion_name.trim())
            ? `${quantity} mL`
            : `${quantity} × ${usage.portion_name}`;
  return `Last used: ${usage.local_date} at ${time} (${amount})`;
}
