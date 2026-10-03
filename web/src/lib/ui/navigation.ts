export type MainSection = 'diary' | 'progress' | 'goals' | 'library';

/** Add-item and settings routes do not belong to a main section. */
export function activeSection(pathname: string): MainSection | null {
  if (pathname === '/diary') return 'diary';
  if (
    pathname === '/' ||
    pathname === '/progress' ||
    pathname.startsWith('/progress/') ||
    ['/weight', '/expenditure', '/balance', '/macros'].includes(pathname)
  )
    return 'progress';
  if (
    pathname === '/goals' ||
    pathname === '/programs' ||
    pathname.startsWith('/programs/')
  )
    return 'goals';
  if (pathname === '/library' || pathname.startsWith('/library/'))
    return 'library';
  return null;
}
