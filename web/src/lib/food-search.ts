export interface Food {
  id: string;
  name: string;
  brand: string | null;
  source: string;
}
export interface Results {
  custom: Food[];
  common: Food[];
  branded: Food[];
}
