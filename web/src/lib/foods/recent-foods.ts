import { api } from '../api';
import type { Food } from './food-search';
import { initialPortion, type Portion } from './portions';

/** A recently logged food with the serving its detail view would offer. */
export interface RecentFood extends Food {
  /** Eaten within an hour of this time of day in the past week. */
  near_time: boolean;
  portions: Portion[];
  default_portion_id: string;
  default_quantity: number;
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

/** Near-time foods first, as the server orders them, then the rest. */
export function recentGroups(foods: RecentFood[]) {
  return [
    { label: 'Around this time', foods: foods.filter((food) => food.near_time) },
    { label: 'Last 3 days', foods: foods.filter((food) => !food.near_time) },
  ].filter((group) => group.foods.length);
}
