import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';

export const load: PageLoad = ({ params }) => {
  if (!['ai', 'export', 'restore', 'import', 'reset'].includes(params.section)) error(404, 'Unknown settings section');
};
