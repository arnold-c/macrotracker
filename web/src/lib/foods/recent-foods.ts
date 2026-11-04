import { api } from '../api';
import type { Food } from './food-search';
import { forPortion, type NutrientPer100g } from './nutrition';
import {
  amountLabel,
  GRAMS_ID,
  initialPortion,
  type Portion,
} from './portions';
import { diaryNutrients } from '../diary/diary-totals';

/** A recently logged food with the serving its detail view would offer. */
export interface RecentFood extends Food {
  /** Eaten within an hour of this time of day in the past week. */
  near_time: boolean;
  portions: Portion[];
  default_portion_id: string;
  default_quantity: number;
  /** Recorded per-100 g core macros; unrecorded ones are absent. */
  macros: NutrientPer100g[];
}

/** Recent foods for the local clock `time` (HH:MM). */
export function loadRecentFoods(time: string): Promise<RecentFood[]> {
  return api<RecentFood[]>(`/foods/recent?time=${encodeURIComponent(time)}`);
}

/** A food's portions and offered serving, from its detail or recents. */
export type Offer = Pick<
  RecentFood,
  'portions' | 'default_portion_id' | 'default_quantity'
>;

/** The serving and quantity a quick add queues, as the detail view would. */
export function offeredAmount(food: Offer): { id: string; quantity: number } {
  return initialPortion(
    food.portions,
    food.default_portion_id,
    food.default_quantity,
  );
}

/** The offered serving and its mass, e.g. "1.5 × 1 cup · 120 g". */
export function servingSize(food: RecentFood): string {
  const amount = offeredAmount(food);
  const portion = food.portions.find((p) => p.id === amount.id);
  const label = amountLabel(portion, amount.quantity);
  return !portion || portion.id === GRAMS_ID
    ? label
    : `${label} · ${Number((portion.grams * amount.quantity).toFixed(1))} g`;
}

/** Main macros for the offered serving; unrecorded ones are unknown. */
export function servingMacros(
  food: RecentFood,
): Record<string, number | undefined> {
  const amount = offeredAmount(food);
  const grams =
    (food.portions.find((p) => p.id === amount.id)?.grams ?? 0) *
    amount.quantity;
  return Object.fromEntries(
    diaryNutrients.map((key) => [key, forPortion(food.macros, key, grams)]),
  );
}

/** Near-time foods first, as the server orders them, then the rest. */
export function recentGroups(foods: RecentFood[]) {
  return [
    { label: 'Around this time', foods: foods.filter((food) => food.near_time) },
    { label: 'Last 3 days', foods: foods.filter((food) => !food.near_time) },
  ].filter((group) => group.foods.length);
}
