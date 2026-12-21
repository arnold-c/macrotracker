// Progressive enhancement only: every page reads fine without this file.
document.documentElement.classList.add('js');

// Search indexes the page as written, before the tabs and copy buttons below
// change it.
const pristineMain = document.querySelector('main')?.cloneNode(true);

const reducedMotion = matchMedia('(prefers-reduced-motion: reduce)').matches;

// Start illustration animations when they scroll into view.
const stageObserver = new IntersectionObserver(
  (entries) => {
    for (const entry of entries) {
      entry.target.classList.toggle('in-view', entry.isIntersecting);
      entry.target
        .querySelectorAll('svg')
        .forEach((svg) =>
          entry.isIntersecting && !reducedMotion
            ? svg.unpauseAnimations?.()
            : svg.pauseAnimations?.(),
        );
    }
  },
  { threshold: 0.25 },
);
document.querySelectorAll('.stage').forEach((stage) => {
  stage.querySelectorAll('svg').forEach((svg) => svg.pauseAnimations?.());
  stageObserver.observe(stage);
});

// Copy buttons on code blocks.
document.querySelectorAll('.code').forEach((block) => {
  const pre = block.querySelector('pre');
  if (!pre || !navigator.clipboard) return;
  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'copy';
  button.textContent = 'Copy';
  button.addEventListener('click', async () => {
    await navigator.clipboard.writeText(pre.innerText.trimEnd());
    button.textContent = 'Copied';
    setTimeout(() => (button.textContent = 'Copy'), 1500);
  });
  block.append(button);
});

// Tabs: <div class="tabs"> with [data-tab] panels; buttons are built here.
document.querySelectorAll('.tabs').forEach((tabs, index) => {
  const panels = [...tabs.querySelectorAll(':scope > [data-tab]')];
  const list = document.createElement('div');
  list.setAttribute('role', 'tablist');
  const buttons = panels.map((panel, i) => {
    const id = `tabs-${index}-${i}`;
    panel.id = `${id}-panel`;
    panel.setAttribute('role', 'tabpanel');
    panel.setAttribute('aria-labelledby', id);
    const button = document.createElement('button');
    button.type = 'button';
    button.id = id;
    button.setAttribute('role', 'tab');
    button.setAttribute('aria-controls', panel.id);
    button.textContent = panel.dataset.tab;
    button.addEventListener('click', () => select(i));
    list.append(button);
    return button;
  });
  function select(selected) {
    buttons.forEach((button, i) => {
      button.setAttribute('aria-selected', String(i === selected));
      button.tabIndex = i === selected ? 0 : -1;
      panels[i].hidden = i !== selected;
    });
  }
  list.addEventListener('keydown', (event) => {
    const current = buttons.indexOf(document.activeElement);
    const step = { ArrowRight: 1, ArrowLeft: -1 }[event.key];
    if (current < 0 || !step) return;
    const next = (current + step + buttons.length) % buttons.length;
    select(next);
    buttons[next].focus();
  });
  tabs.prepend(list);
  select(0);
});

// Highlight the section being read in the features table of contents.
const tocLinks = new Map(
  [...document.querySelectorAll('.toc a[href^="#"]')].map((link) => [
    link.getAttribute('href').slice(1),
    link,
  ]),
);
if (tocLinks.size) {
  const sectionObserver = new IntersectionObserver(
    (entries) => {
      for (const entry of entries) {
        if (!entry.isIntersecting) continue;
        tocLinks.forEach((link) => link.classList.remove('active'));
        tocLinks.get(entry.target.id)?.classList.add('active');
      }
    },
    { rootMargin: '-30% 0px -60% 0px' },
  );
  tocLinks.forEach((_, id) => {
    const section = document.getElementById(id);
    if (section) sectionObserver.observe(section);
  });
}

// AI describe demo: type the description, think, then reveal proposals.
document.querySelectorAll('[data-describe]').forEach((demo) => {
  const target = demo.querySelector('[data-typed]');
  const thinking = demo.querySelector('.thinking');
  const proposals = [...demo.querySelectorAll('.proposal, .reveal')];
  const text = target.textContent;
  if (reducedMotion) {
    thinking.hidden = true;
    return;
  }
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const visible = () => demo.closest('.stage')?.classList.contains('in-view');
  async function loop() {
    for (;;) {
      while (!visible()) await wait(300);
      proposals.forEach((p) => p.classList.add('pending'));
      thinking.hidden = true;
      target.textContent = '';
      for (const character of text) {
        target.textContent += character;
        await wait(38);
      }
      thinking.hidden = false;
      await wait(1400);
      thinking.hidden = true;
      for (const proposal of proposals) {
        proposal.classList.remove('pending');
        await wait(450);
      }
      await wait(5000);
    }
  }
  loop();
});

// ⌘K / Ctrl+K (or /) search across the guide. The index is built on first
// open from the pages in the header navigation: one entry per page and per
// element with an id and a heading, so new sections are found automatically.
// It is wired up at the end of this file.
function setUpSearch(header, navLinks) {
  const mac = /Mac|iPhone|iPad/.test(navigator.userAgent);
  const shortcut = mac ? '⌘K' : 'Ctrl K';

  const button = document.createElement('button');
  button.type = 'button';
  button.className = 'search-button';
  button.setAttribute('aria-haspopup', 'dialog');
  button.innerHTML = `<span aria-hidden="true">⌕</span> Search <kbd>${shortcut}</kbd>`;
  header.append(button);

  const dialog = document.createElement('dialog');
  dialog.className = 'search-dialog';
  dialog.setAttribute('aria-label', 'Search the guide');
  dialog.innerHTML = `
    <div class="search-panel">
      <div class="search-field">
        <span aria-hidden="true">⌕</span>
        <input type="text" role="combobox" aria-expanded="true"
          aria-controls="search-results" aria-autocomplete="list"
          aria-label="Search the guide" placeholder="Search the guide…"
          autocomplete="off" spellcheck="false" />
        <kbd>esc</kbd>
      </div>
      <ul id="search-results" role="listbox" aria-label="Results"></ul>
      <p class="search-status" aria-live="polite"></p>
      <footer><span><kbd>↑</kbd><kbd>↓</kbd> move</span>
        <span><kbd>↵</kbd> open</span><span><kbd>esc</kbd> close</span></footer>
    </div>`;
  document.body.append(dialog);

  const input = dialog.querySelector('input');
  const list = dialog.querySelector('ul');
  const status = dialog.querySelector('.search-status');
  let index;
  let results = [];
  let active = 0;

  async function open() {
    if (dialog.open) return;
    dialog.showModal();
    input.select();
    if (!index) {
      status.textContent = 'Loading…';
      index = await buildIndex(navLinks);
    }
    update();
  }

  function update() {
    results = search(index, input.value);
    active = 0;
    render();
  }

  function render() {
    const words = terms(input.value);
    list.innerHTML = results
      .map(
        (entry, i) => `
        <li role="option" id="search-option-${i}" aria-selected="${i === active}">
          <a href="${escapeHtml(entry.url)}" tabindex="-1">
            <span class="search-title">${highlight(entry.title, words)}</span>
            <span class="search-section">${escapeHtml(entry.section)}</span>
            ${words.length ? `<span class="search-snippet">${snippet(entry.body, words)}</span>` : ''}
          </a>
        </li>`,
      )
      .join('');
    input.setAttribute(
      'aria-activedescendant',
      results.length ? `search-option-${active}` : '',
    );
    status.textContent = !input.value.trim()
      ? 'Pages in this guide'
      : results.length
        ? `${results.length} result${results.length === 1 ? '' : 's'}`
        : `No results for “${input.value.trim()}”`;
  }

  function move(step) {
    if (!results.length) return;
    active = (active + step + results.length) % results.length;
    list.querySelectorAll('[role="option"]').forEach((option, i) => {
      option.setAttribute('aria-selected', String(i === active));
    });
    input.setAttribute('aria-activedescendant', `search-option-${active}`);
    list.children[active].scrollIntoView({ block: 'nearest' });
  }

  function go(i) {
    const entry = results[i];
    if (!entry) return;
    dialog.close();
    location.href = entry.url;
  }

  button.addEventListener('click', open);
  input.addEventListener('input', update);
  input.addEventListener('keydown', (event) => {
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      move(event.key === 'ArrowDown' ? 1 : -1);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      go(active);
    }
  });
  list.addEventListener('click', (event) => {
    const option = event.target.closest('[role="option"]');
    // Modified clicks (open in a new tab or window) keep the browser default.
    if (!option || event.metaKey || event.ctrlKey || event.shiftKey) return;
    event.preventDefault();
    go([...list.children].indexOf(option));
  });
  list.addEventListener('mousemove', (event) => {
    const option = event.target.closest('[role="option"]');
    const i = [...list.children].indexOf(option);
    if (i >= 0 && i !== active) move(i - active);
  });
  // A click on the backdrop lands on the dialog itself, outside the panel.
  dialog.addEventListener('click', (event) => {
    if (event.target === dialog) dialog.close();
  });
  document.addEventListener('keydown', (event) => {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      dialog.open ? dialog.close() : open();
    } else if (event.key === '/' && !dialog.open && !isTyping(event.target)) {
      event.preventDefault();
      open();
    }
  });
}

function isTyping(target) {
  return target.closest?.('input, textarea, select, [contenteditable]');
}

// ---------- Index ----------
const normalise = (text) => text.replace(/\s+/g, ' ').trim();
// Illustrations and tags are not searchable text, and sub-sections (an id
// with its own heading) get their own entries.
function searchableText(element) {
  const clone = element.cloneNode(true);
  clone.querySelectorAll('figure, script, .tag').forEach((node) => node.remove());
  clone.querySelectorAll('[id]').forEach((node) => {
    if (node.querySelector('h1, h2, h3')) node.remove();
  });
  return normalise(clone.textContent);
}

function entry(title, section, body, url, page = false) {
  return {
    title,
    section,
    body,
    url,
    page,
    lower: {
      title: title.toLowerCase(),
      section: section.toLowerCase(),
      body: body.toLowerCase(),
    },
  };
}

function pageEntries(main, url, label) {
  if (!main) return [];
  const h1 = main.querySelector('h1');
  const title = h1 ? searchableText(h1) : label;
  const sections = [...main.querySelectorAll('[id]')].flatMap((element) => {
    const heading = element.querySelector('h2, h3');
    if (!heading) return [];
    const eyebrow = element.querySelector(
      ':scope > .eyebrow, :scope > div > .eyebrow',
    );
    return [
      entry(
        searchableText(heading),
        eyebrow ? `${label} › ${normalise(eyebrow.textContent)}` : label,
        searchableText(element),
        `${url}#${element.id}`,
      ),
    ];
  });
  const page = entry(title, label, searchableText(main), url || '#', true);
  return [page, ...sections];
}

async function loadPage(link) {
  const label = normalise(link.textContent);
  // Links within the current page stay in-page (no reload or redirect).
  if (link.getAttribute('aria-current') === 'page') {
    return pageEntries(pristineMain, '', label);
  }
  const url = link.getAttribute('href');
  const response = await fetch(url);
  if (!response.ok) throw new Error(`${url}: ${response.status}`);
  const doc = new DOMParser().parseFromString(
    await response.text(),
    'text/html',
  );
  return pageEntries(doc.querySelector('main'), url, label);
}

// Pages that cannot be fetched (e.g. when opened from file://) are skipped.
async function buildIndex(navLinks) {
  const pages = await Promise.allSettled(navLinks.map(loadPage));
  return pages.flatMap((page) =>
    page.status === 'fulfilled' ? page.value : [],
  );
}

// ---------- Matching ----------
const terms = (query) => query.toLowerCase().split(/\s+/).filter(Boolean);

function occurrences(text, word) {
  let count = 0;
  for (let i = text.indexOf(word); i >= 0; i = text.indexOf(word, i + 1)) {
    count += 1;
  }
  return count;
}

// Every word must appear somewhere; title matches outrank section names,
// which outrank body text.
function score({ lower }, words) {
  let total = 0;
  for (const word of words) {
    const inTitle = lower.title.includes(word);
    const inSection = lower.section.includes(word);
    const inBody = occurrences(lower.body, word);
    if (!inTitle && !inSection && !inBody) return 0;
    total += (inTitle ? 10 : 0) + (inSection ? 4 : 0) + Math.min(inBody, 5);
  }
  return total;
}

function search(index, query) {
  const words = terms(query);
  if (!words.length) return index.filter((e) => e.page);
  return index
    .map((e) => ({ e, score: score(e, words) }))
    .filter((r) => r.score > 0)
    .sort((a, b) => b.score - a.score)
    .slice(0, 12)
    .map((r) => r.e);
}

// ---------- Display ----------
const escapeHtml = (text) =>
  text.replace(
    /[&<>"]/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c],
  );
const escapeRegExp = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');

function highlight(text, words) {
  if (!words.length) return escapeHtml(text);
  const pattern = new RegExp(`(${words.map(escapeRegExp).join('|')})`, 'gi');
  // split() with a capture group puts the matches at odd indexes.
  return text
    .split(pattern)
    .map((part, i) =>
      i % 2 ? `<mark>${escapeHtml(part)}</mark>` : escapeHtml(part),
    )
    .join('');
}

function snippet(body, words) {
  const lower = body.toLowerCase();
  const hits = words.map((w) => lower.indexOf(w)).filter((i) => i >= 0);
  const first = hits.length ? Math.min(...hits) : 0;
  const start = Math.max(0, first - 50);
  const end = Math.min(body.length, start + 160);
  const text = body.slice(start, end);
  return `${start > 0 ? '…' : ''}${highlight(text, words)}${end < body.length ? '…' : ''}`;
}

{
  const header = document.querySelector('.site-header .inner');
  const navLinks = [...document.querySelectorAll('.site-nav a')];
  if (header && navLinks.length) setUpSearch(header, navLinks);
}
