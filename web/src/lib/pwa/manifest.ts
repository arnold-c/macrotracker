// Web app manifest for installation (Chrome/Brave on Android require a
// linked manifest with 192 px and 512 px icons plus a service worker).
export const THEME_COLOUR = '#172519';
export const BACKGROUND_COLOUR = '#f6f4ef';
/** 180 px is the iOS home-screen size; 192/512 are required by Chromium. */
export const ICON_SIZES = [180, 192, 512] as const;
const MANIFEST_ICON_SIZES = [192, 512] as const;

export const iconPath = (size: number) => `/icons/icon-${size}.png`;

export function iconSize(param: string): number | undefined {
  return ICON_SIZES.find((size) => String(size) === param);
}

export const manifest = {
  id: '/',
  name: 'Fitness Tracker',
  short_name: 'Fitness',
  start_url: '/',
  scope: '/',
  display: 'standalone',
  theme_color: THEME_COLOUR,
  background_color: BACKGROUND_COLOUR,
  icons: MANIFEST_ICON_SIZES.flatMap((size) =>
    ['any', 'maskable'].map((purpose) => ({
      src: iconPath(size),
      sizes: `${size}x${size}`,
      type: 'image/png',
      purpose,
    })),
  ),
};
