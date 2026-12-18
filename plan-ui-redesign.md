# UI redesign plan

Goal: move the web app (`web/`, SvelteKit) from a basic Bootstrap-like look
to a clean, luxury editorial look. Inspirations: Elyse Residence, VineWinner,
open-source AI tool landing page, DoubleZero, Veggy AI nutrition (Dribbble).

Status: superseded. The editorial look below (square corners, Cormorant,
dark green, no dark mode) was replaced by a rounded, modern design system:
Inter with optical sizing, an orange accent, semantic colour tokens in
`web/src/app.css`, and light/dark themes chosen in the header or Settings →
Appearance (`web/src/lib/ui/theme.ts`), with user-defined colour schemes
(`web/src/lib/ui/colour-schemes.ts`). Layout decisions that still hold (sidebar /
bottom bar, hidden-by-default row actions, drag and drop) are kept.

Earlier status: historical proposal, not a current implementation checklist. Fonts,
editorial tokens, navigation and substantial diary/chart changes now exist;
this document's findings and suggested implementation mechanisms describe
the pre-redesign code. Do not rerun it as if unstarted. Current behavior is
in `CONTEXT.md` and `plan.md`; simplification ownership/validation is tracked
in `plan-codebase-simplification.md`. Parallax, visual/accessibility polish and
real-device acceptance must be assessed separately, not inferred complete.
Current UI owners are under `web/src/lib/{ui,diary,progress,ai}/`.

## Decisions

- **Corners:** square everywhere (`--radius: 0`). Only true circles
  (progress ring, radio dots) are round. No pill or bubble shapes.
- **Fonts (self-hosted via `@fontsource-variable/*`):**
  - Serif for headings and big numerals: **Cormorant Garamond**. It is
    delicate, so use it at 24px and up only.
  - Sans for body and UI: **Inter** (or Geist), tabular numerals in data.
- **Colour:** replace the current green (`#2c633a`) with a far darker green
  (about `#0f2a1a` for ink and primary, `#1b3d28` for hover). Warm stone
  background, hairline borders, faint green tints for hover. Macro colours
  are muted and defined once (extend `web/src/lib/progress/report-colors.ts`).
- **Icons:** `@lucide/svelte`.
- **No dark mode.**
- **Dependencies approved:** `@fontsource-variable/*`, `@lucide/svelte`,
  `svelte-dnd-action` (or equivalent) for drag and drop.

## Historical pre-redesign state (findings)

- Styling is almost all in `web/src/app.css` (about 100 dense one-liner
  rules, global classes). Only `DiaryCalendar.svelte` and
  `AiWorking.svelte` have scoped `<style>`.
- Colours and radii are hard-coded and repeated (`#2c633a`, `#dce5d9`,
  `#f8faf5`, `#172519`; radii of `.5rem`, `.6rem`, `1rem`, `999px`).
- Bubble look: `.card` (1rem radius), pill buttons (`.selected-actions
  button`, `.portion-pills label`), floating rounded `.main-nav`,
  `.action`, `.add-options`.
- Font is `system-ui`, no web font. Only icon is the inline settings cog
  in `AppHeader.svelte`. Nav and buttons are text only. Macros are plain
  text.
- Diary is a stack of identical cards (one per entry and per hour header).
  Charts are white boxes with thin borders.

## Steps

### 1. Tokens and restructure (structural, no visual change)
- Add CSS variables in `:root`: colour, radius, spacing, hairline, shadow,
  fonts, `--nav-width`.
- Replace hard-coded hex and radius values with the variables.
- Split `app.css` into readable multi-line sections: base, layout, nav,
  forms and buttons, cards, charts.
- Replace `--bottom-nav-space` with a layout variable that reflects
  whether the nav is visible.

### 2. Fonts and type scale
- Install fonts, import them in `web/src/routes/+layout.svelte`.
- Serif on `h1`, `h2`, and hero numerals (kcal). Sans elsewhere.
- Small uppercase letter-spaced labels. `font-variant-numeric:
  tabular-nums` on data.

### 3. Flatten the UI
- Remove all border-radius (pills, chips, inputs, add menu, video,
  `.swatch`).
- `.card` only for hero panels and report tiles: 1px hairline border, no
  shadow, subtle tint.
- Pills become square segmented controls or underline tabs.
- Rectangular buttons: primary solid dark green, secondary outlined.

### 4. Icon-over-label actions and hover behaviour
- New small component (e.g. `IconAction.svelte`): icon on top, small text
  label below. Used for nav items, the add menu and row actions.
- On hover/focus, inside `@media (hover: hover)` only:
  - label goes bolder
  - item moves forward a touch (`translateY(-2px)` or `scale(1.03)`)
  - faint green tint behind it
  - short transition
- Reserve bold width (or use variable-font weight) so bolding does not
  shift layout. Respect `prefers-reduced-motion`.
- Clear `:focus-visible` outline. `aria-current` styling for the active
  item.

### 5. Navigation (`AppHeader.svelte`, new `NavMenu.svelte`)
- **Desktop:** left sidebar. Settings cog at the top, then Diary,
  Progress, Goals & Programs, Library as icon-over-label items. The add
  menu (`+`) lives in the sidebar as a squared popover with icons.
- **Mobile:** full-width bottom bar, flush to the screen edges, top
  hairline, safe-area padding. Active item gets a top-border indicator.
- **Hide/show:**
  - Desktop: `<` / `>` caret on the sidebar edge collapses it to zero
    width. A slim edge handle stays to bring it back.
  - Mobile: vertical caret on the bar's top edge slides it off-screen,
    leaving a small tab with the opposite caret.
  - Persist in `localStorage`. `main` padding and width react through the
    layout variable.
  - `aria-expanded`, `aria-controls`, labelled buttons ("Hide menu" /
    "Show menu").
- Keep the existing `activeSection` logic (`web/src/lib/ui/navigation`).

### 6. Diary redesign (`web/src/routes/diary/+page.svelte`,
`DiaryCalendar.svelte`)

**Overview (hero panel):**
- Large serif kcal-remaining figure.
- Three macro columns (protein, carbs, fat), each with an icon, a thin
  progress bar, and a "left" figure (e.g. "42 g left"). Works in both
  Remaining and Consumed views, with the target as the bar max.
- Icons: flame (kcal), drumstick/beef (protein), wheat (carbs), droplet
  (fat).
- Remaining/Consumed toggle becomes underline tabs.

**Timeline:**
- Vertical hairline rule; hour labels in serif on the left.
- **Parallax:** hour labels move slower than the content and slide **up
  behind** the sticky overview panel (overview has higher z-index and an
  opaque background). Use CSS scroll-driven animation
  (`animation-timeline: scroll()`) with a small JS fallback. Disable
  under `prefers-reduced-motion`. Prototype on its own first and check on
  mobile.
- Each hour header shows hour kcal plus macro icons with per-hour values
  (replaces the "Protein 12 g · Carbs ..." text).

**Entries:**
- Flat rows separated by hairlines, no card per row.
- Name and brand left. kcal right in tabular numerals, with small
  icon-plus-grams macros.
- **Edit and Remove are hidden by default**, and appear only when a row
  is selected, as icon-over-label actions in an inline strip.
- Selecting a row (click/tap, or the keyboard-accessible checkbox)
  reveals the actions. Fold the existing multi-select bar (Reassign, Copy,
  Create recipe, Remove) into the same revealed strip.

**Drag and drop (same date only):**
- Drag a row (or the multi-selection) onto another hour block. It moves
  to the **top of that hour** (minutes reset to :00).
- Call the existing `/diary/transfer` endpoint with `copy: false`, the
  same `local_date`, and `eaten_at` set to the top of the target hour.
- Use `svelte-dnd-action` (works with touch). Highlight the drop target
  with an accent hairline.
- Optimistic update with rollback on error.
- Keep the existing "Reassign" control as the keyboard alternative.
- No cross-date dropping. The calendar is not a drop target.

**Calendar:** restyle `DiaryCalendar` as a clean week strip with square
day cells and a filled square for the selected day.

### 7. Charts and progress tiles (`ProgressDashboard.svelte`,
`TimeChart.svelte`, report pages)
- All charts get **labelled axes** (title and units, e.g. "Date",
  "Weight (kg)") and **arrowheads** on both axes (SVG `<marker>`).
- Tick labels in sans, tabular. Faint hairline gridlines. 1.5px lines.
  Remove the white box and rounded border.
- Dashboard sparklines (300x90 viewBox): add compact axis labels (start
  and end dates, units) and small arrowheads. Check it does not crowd.
- Tiles: large serif figure, icon (weight, expenditure, balance, intake),
  open arrow.
- Restyle `ProgramStrip` flat. `ProgressTabs` and `SettingsTabs` become
  underline tabs.

### 8. Forms and remaining pages
- Inputs: hairline border, small uppercase labels. Search gets a leading
  icon.
- Portion picker becomes a square segmented control.
- Food search, settings, goals, library, recipe, scan, describe: one
  shared row pattern.
- Empty states: whitespace, serif headline, one line of copy.
- Restyle `AiWorking` and `AiTrace` to match.

### 9. Polish
- Short transitions, responsive checks at 375, 768 and 1440px, contrast
  check on the dark green, remove unused CSS.

## Notes
- Steps 1-3 mostly touch `app.css` plus a few imports, so they can start
  even while other work is happening in Svelte files.
- The parallax (step 6) is the riskiest piece. Prototype separately.
- Follow repo conventions: small focused revisions, `jj` for commits,
  titles like `web: brief summary`, and state in the body whether the
  change is structural or behavioural.
