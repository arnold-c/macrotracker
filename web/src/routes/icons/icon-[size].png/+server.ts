import { error } from '@sveltejs/kit';
import { iconPng } from '$lib/pwa/icon';
import { ICON_SIZES, iconSize } from '$lib/pwa/manifest';
import type { EntryGenerator, RequestHandler } from './$types';

export const prerender = true;

export const entries: EntryGenerator = () =>
  ICON_SIZES.map((size) => ({ size: String(size) }));

export const GET: RequestHandler = async ({ params }) => {
  const size = iconSize(params.size);
  if (size === undefined) error(404, 'Unknown icon size');
  return new Response(await iconPng(size), {
    headers: { 'content-type': 'image/png' },
  });
};
