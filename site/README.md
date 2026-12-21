# Macro Tracker guide site

A static website that walks through the app's features, installation and
hosting. It is plain HTML, CSS and a little JavaScript in `public/`, with no
build step, served by Cloudflare Workers static assets (`wrangler.jsonc`,
no Worker script).

| Page | Contents |
| --- | --- |
| `index.html` | Overview and feature summary |
| `features.html` | Walkthrough of every feature, with animated mock-ups |
| `install.html` | Installing (Homebrew, download or source), configuring and running the server |
| `hosting.html` | Tailscale/Caddy/Cloudflare DNS hosting; laptop and phone setup |

The illustrations are HTML/CSS/SVG drawings of the real screens, so they
follow the visitor's light/dark mode and need no image files. Animations
start when scrolled into view and are disabled for `prefers-reduced-motion`.
To use real screenshots instead, put them in `public/img/` and replace a
figure's `.phone` element with an `<img>`.

## Preview locally

Any static file server works, for example opening `public/index.html`
directly. To preview exactly as Workers serves it (clean URLs, `_headers`,
404 page):

```sh
cd site
npx wrangler dev
```

## Deploy to Cloudflare Workers

1. Install Node.js and sign in once: `npx wrangler login`.
2. From this directory: `npx wrangler deploy`.

   (`just site_deploy` runs the same from the repository root.)

The site is published at `https://macro-tracker-guide.<your-subdomain>.workers.dev`.
To change the name, edit `name` in `wrangler.jsonc`.

### Custom domain

In the Cloudflare dashboard, open **Workers & Pages → macro-tracker-guide →
Settings → Domains & Routes → Add → Custom domain** and enter, for example,
`guide.example.com`. Cloudflare creates the DNS record and certificate.

Use a different host name from the private app (for example `guide.` rather
than `fitness.`). The guide is public; the app's DNS-only record must stay
pointed at the Tailscale address, as described in `hosting.html`.

### Deploy on every push (optional)

**Workers & Pages → Create → Import a repository**, choose this repository,
set the root directory to `site` and the deploy command to
`npx wrangler deploy`. No build command is needed.

## Editing

- Shared styles: `public/styles.css` (colours match `web/src/app.css`).
- Behaviour (copy buttons, tabs, table-of-contents highlighting, the AI
  describe typing demo, starting animations in view, search): `public/site.js`.
- Search (⌘K / Ctrl+K, `/` or the header button) indexes, on first open, the
  pages linked in the header navigation: one result per page and per element
  with an `id` and an `h2`/`h3` heading. Give new sections an `id` and they
  become searchable; text inside `figure` illustrations is ignored. Pages are
  fetched, so under `file://` only the current page is searchable.
- Security and cache headers: `public/_headers`. The content security policy
  allows inline `style` attributes, which the mock-ups use for bar widths
  and animation delays, but no inline scripts.
- The header and footer are repeated in each page; update all four (and
  `404.html`) when adding a page.
