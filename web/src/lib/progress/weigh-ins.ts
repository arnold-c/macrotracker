/** Wire records: distinct from chart projections with a `value` field. */
export interface WeighIn {
  id: string;
  measured_at: string;
  local_date: string;
  kg: number;
}

export interface TrendPoint {
  date: string;
  kg: number;
}

export type WeightUnit = 'kg' | 'lb';
