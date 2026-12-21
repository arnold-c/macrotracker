import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';

export const load: PageLoad = ({ params }) => {
  if (
    ![
      'user',
      'appearance',
      'app',
      'tandoor',
      'ai',
      'accounts',
      'export',
      'restore',
      'import',
      'reset',
    ].includes(params.section)
  )
    error(404, 'Unknown settings section');
};
