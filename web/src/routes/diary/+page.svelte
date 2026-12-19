<script lang="ts">
  import { writeDiaryRecipe } from '$lib/recipes/recipe-handoff';
  import { loadFoodDetail } from '$lib/foods/food-detail';
  import { reportQuery } from '$lib/api';
  import { json } from '$lib/api';
  import { onMount, tick } from 'svelte';
  import { goto } from '$app/navigation';
  import {
    api,
    ApiError,
    deviceTimeZone,
    amount,
    localDay,
    moveDay,
    type DiaryEntry,
    type TodaySummary,
  } from '$lib/api';
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import AddMenu from '$lib/ui/AddMenu.svelte';
  import {
    diaryHours,
    isEmptyHour,
    hourPreview,
    isShadowEntry,
    hourOf,
    type HourGroup,
    type DiaryHourPreferences,
  } from '$lib/diary/diary-hours';
  import MacroSummary from '$lib/progress/MacroSummary.svelte';
  import {
    calorieColor,
    diaryNutrients as keys,
    diaryProgress,
    diaryTotals,
  } from '$lib/diary/diary-totals';
  import { previewNutrients } from '$lib/diary/amount-preview';
  import { dragHandleZone, dragHandle, TRIGGERS } from 'svelte-dnd-action';
  import { holdToSelect, selectionHoldMs } from '$lib/diary/hold-to-select';
  import { armDiaryDrag, beginHeldDiaryDrag } from '$lib/diary/held-diary-drag';
  import { swipeDays } from '$lib/diary/swipe-days';
  import { swipeDeleteRows, swipeDeleteIds } from '$lib/diary/swipe-delete';
  import {
    Flame,
    Drumstick,
    Wheat,
    Droplet,
    ChevronDown,
    ChevronUp,
    Trash2,
  } from '@lucide/svelte';
  import PortionPicker from '$lib/foods/PortionPicker.svelte';
  import DiaryCalendar from '$lib/diary/DiaryCalendar.svelte';
  import DiaryQueue from '$lib/diary/DiaryQueue.svelte';
  import ShareItems from '$lib/foods/ShareItems.svelte';
  import UndoButton from '$lib/ui/UndoButton.svelte';
  import { diaryShareItems } from '$lib/foods/sharing';
  import DiaryRecipeEdit from '$lib/recipes/DiaryRecipeEdit.svelte';
  import {
    recipeDraft,
    type DiaryRecipe,
    type RecipeDetails,
    type RecipeMode,
  } from '$lib/diary/diary-recipes';
  import { diaryQueue } from '$lib/diary/diary-queue';
  import { queuedCopies } from '$lib/diary/queued-copies';
  import { destinationTimes, entryTime } from '$lib/diary/diary-destination';
  import { selectionScrollDelta } from '$lib/diary/diary-selection';
  import { diarySelectionRange } from '$lib/diary/diary-selection';
  import {
    overviewFoldedAt,
    preserveOverviewScrollRange,
  } from '$lib/diary/diary-overview';
  import type { Portion } from '$lib/foods/portions';
  import {
    balanceTones,
    monthWindow,
    type BalanceTone,
    type DayBalance,
  } from '$lib/diary/calendar-balance';
  import type { WeekStart } from '$lib/diary/diary-calendar';
  let weekStart = $state<WeekStart>('monday');
  let loggedDates = $state<string[]>([]);
  let tones = $state<Record<string, BalanceTone>>({});
  // Replace the tones within [from, to]; days outside it keep their colour. Colours are optional, so failures are ignored.
  async function loadBalances(from: string, to: string) {
    try {
      const days = await api<DayBalance[]>(
        `/diary/balance${reportQuery({ from: from, to: to }, localDay(new Date()))}`,
      );
      const kept = Object.fromEntries(
        Object.entries(tones).filter(([day]) => day < from || day > to),
      );
      tones = { ...kept, ...balanceTones(days) };
    } catch {
      /* calendar falls back to plain logged-day colouring */
    }
  }
  import {
    isMassOnly,
    isVolumeOnly,
    millilitrePortion,
    portionChoices,
  } from '$lib/foods/portions';

  let date = $state('');
  let entries = $state<DiaryEntry[]>([]);
  let summary = $state<TodaySummary | null>(null);
  let totalsView = $state<'remaining' | 'consumed'>('remaining');
  const dailyValues = $derived(summary ? diaryTotals(summary, totalsView) : []);
  const consumedValues = $derived(
    summary ? diaryTotals(summary, 'consumed') : [],
  );
  const progress = $derived(summary ? diaryProgress(summary) : []);
  const caloriesTone = $derived(summary ? calorieColor(summary) : undefined);
  const overBy = (fraction: number) => Math.max(0, fraction - 1);
  const macroRows = $derived([
    { name: 'Protein', cls: 'protein', icon: Drumstick, index: 1 },
    { name: 'Carbs', cls: 'carbs', icon: Wheat, index: 2 },
    { name: 'Fat', cls: 'fat', icon: Droplet, index: 3 },
  ]);
  let loading = $state(false);
  let error = $state('');
  let request = 0;
  let editing = $state('');
  let editRequest = 0;
  let editPortions = $state<{ id: string; name: string; grams: number }[]>([]);
  let editPortion = $state('');
  let editQuantity = $state(1);
  let editRecipe = $state<DiaryRecipe | null>(null);
  let oneTimeEdit = $state(false);
  let recipeMode = $state<RecipeMode>('whole');
  let selected = $state<string[]>([]);
  let selectionAnchor: string | null = null;
  const shareItems = $derived(diaryShareItems(entries, selected));
  let overviewFolded = $state(false);
  let overviewMarker = $state<HTMLElement>();
  let overviewManual = false;
  let selectionScrolling = false;
  let compactScreen = $state(false);
  const compactViewport = '(max-width: 899.98px), (max-height: 900px)';
  function toggleOverview() {
    overviewManual = true;
    overviewFolded = !overviewFolded;
  }
  function updateOverview() {
    compactScreen = matchMedia(compactViewport).matches;
    if (!overviewMarker || !compactScreen) return;
    const top = overviewMarker.getBoundingClientRect().top;
    overviewFolded = overviewFoldedAt(top, overviewFolded, overviewManual);
  }
  let overviewPanel = $state<HTMLElement>();
  let actionsFolded = $state(false);
  let selectionActionsVisible = $state(false);
  const hasSelection = $derived(selected.length > 0);
  $effect(() => {
    if (!hasSelection) {
      actionsFolded = false;
      selectionActionsVisible = false;
    }
  });
  // Selection does not change the overview's expanded state.
  let destinationDate = $state('');
  let destinationTime = $state('');
  let timeChosen = false;
  let transferring = $state(false);
  let mobileHours = $state(false);
  let desktopHours = $state(false);
  let mobileLayout = $state(false);
  const showAllHours = $derived(mobileLayout ? mobileHours : desktopHours);
  let hourPreferencesReady = $state(false);
  let savingHours = $state(false);
  async function toggleEmptyHours() {
    if (!hourPreferencesReady || savingHours || transferring || dropHour) return;
    savingHours = true;
    error = '';
    const next = !showAllHours;
    const mobile = mobileLayout;
    try {
      await api<void>('/preferences', {
        method: 'PUT',
        ...json(mobile ? { diary_show_all_hours_mobile: next } : { diary_show_all_hours: next }),
      });
      if (mobile) mobileHours = next;
      else desktopHours = next;
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not save diary display preference';
    } finally {
      savingHours = false;
    }
  }
  let startHour = $state(0);
  let endHour = $state(23);
  const groupEntries = (list: DiaryEntry[]) =>
    diaryHours(list, showAllHours, startHour, endHour);
  let groups = $state<HourGroup[]>([]);
  $effect(() => {
    groups = groupEntries(entries);
  });

  // Drag and drop between hours of the current day; drops land on the top of the hour.
  let dropHour = $state('');
  let dragCanceled = false;
  let suppressEntryClickUntil = 0;
  type HoldItems = { items: DiaryEntry[]; draggable: boolean };
  function holdItems(node: HTMLElement, options: HoldItems) {
    let current = options;
    const action = holdToSelect(node, async (hold) => {
      if (transferring || !current.items.length) return;
      const { items, draggable } = current;
      const gesture = beginHeldDiaryDrag(node, hold, {
        onRelease(moved) {
          if (
            !moved &&
            !transferring &&
            items.some((item) => selected.includes(item.id))
          ) {
            void revealSelection(node);
          }
        },
        onCancel() {
          dragCanceled = true;
          selectionActionsVisible = false;
        },
      });
      if (!allSelected(items)) await toggle(items, false);
      else {
        selectionActionsVisible = false;
        await tick();
      }
      if (draggable && !transferring) gesture?.arm();
    });
    return {
      update(options: HoldItems) {
        current = options;
      },
      destroy: action.destroy,
    };
  }
  function startMouseDrag(event: MouseEvent, entry: DiaryEntry) {
    if (event.button !== 0 || transferring || !selected.includes(entry.id))
      return;
    if (
      (event.target as HTMLElement).closest(
        'input, button:not(.entry-name), a, form, label, .diary-drag-start',
      )
    )
      return;
    armDiaryDrag(event.currentTarget as HTMLElement, {
      x: event.clientX,
      y: event.clientY,
    });
  }
  function considerDrop(
    hour: string,
    event: CustomEvent<{ items: DiaryEntry[]; info: { trigger: string } }>,
  ) {
    if (event.detail.info.trigger === TRIGGERS.DRAG_STARTED) {
      dragCanceled = false;
      selectionActionsVisible = false;
      suppressEntryClickUntil = Date.now() + 800;
    }
    dropHour = hour;
    groups = groups.map((group) =>
      group.hour === hour
        ? hourPreview(group, event.detail.items, event.detail.info.trigger)
        : group,
    );
  }
  async function finalizeDrop(
    hour: string,
    event: CustomEvent<{ items: DiaryEntry[]; info: { id: string } }>,
  ) {
    dropHour = '';
    suppressEntryClickUntil = Date.now() + 800;
    if (dragCanceled) {
      groups = groupEntries(entries);
      return;
    }
    const group = groups.find((g) => g.hour === hour);
    if (group) {
      group.items = event.detail.items;
      group.previewOutside = false;
    }
    const moved = event.detail.items.find(
      (item) => item.id === event.detail.info.id,
    );
    if (!moved || !selected.includes(moved.id) || hourOf(moved) === hour)
      return;
    const ids = [...selected];
    const when = new Date(`${date}T${hour}:00:00`);
    transferring = true;
    error = '';
    try {
      await api<void>('/diary/transfer', {
        method: 'POST',
        ...json({
          ids,
          eaten_at: when.toISOString(),
          local_date: date,
          time_zone: deviceTimeZone(),
          copy: false,
        }),
      });
      selected = [];
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not move entry';
    } finally {
      transferring = false;
    }
    const failure = error;
    await load(date, true);
    error = failure;
  }

  // Parallax: hour labels lag behind their content and slip under the sticky overview.
  let timeline: HTMLElement | undefined = $state();
  let frame = 0;
  function parallax() {
    if (!timeline || matchMedia('(prefers-reduced-motion: reduce)').matches)
      return;
    const overview =
      document.querySelector('.overview')?.getBoundingClientRect().bottom ?? 0;
    for (const block of timeline.querySelectorAll<HTMLElement>('.hour-block')) {
      const label = block.querySelector<HTMLElement>('.hour-label');
      if (!label) continue;
      const rect = block.getBoundingClientRect();
      const room = Math.max(0, rect.height - label.offsetHeight);
      const shift = Math.min(room, Math.max(0, (overview - rect.top) * 0.4));
      label.style.setProperty('--parallax', `${shift}px`);
    }
  }
  const onScroll = () => {
    cancelAnimationFrame(frame);
    frame = requestAnimationFrame(() => {
      if (!selectionScrolling) updateOverview();
      selectionScrolling = false;
      parallax();
    });
  };
  $effect(() => {
    void groups;
    requestAnimationFrame(parallax);
  });
  const clickRow = (event: MouseEvent, entry: DiaryEntry) => {
    if (
      (event.target as HTMLElement).closest(
        'input, button, a, form, label, .diary-drag-start',
      )
    )
      return;
    activateEntry(entry, event);
  };
  function activateEntry(entry: DiaryEntry, event?: MouseEvent) {
    if (
      transferring ||
      (event?.detail !== 0 && Date.now() < suppressEntryClickUntil)
    )
      return;
    if (hasSelection) void toggle([entry]);
    else void edit(entry);
  }
  function clickHour(event: MouseEvent, items: DiaryEntry[]) {
    if (
      (event.target as HTMLElement).closest('input, label, .add-menu') ||
      transferring ||
      !items.length
    )
      return;
    if (hasSelection || event.detail === 0) void toggle(items);
  }
  const allSelected = (items: DiaryEntry[]) =>
    items.length > 0 && items.every((item) => selected.includes(item.id));
  function clickEntryCheckbox(event: MouseEvent, entry: DiaryEntry) {
    const ordered = groups.flatMap((group) => group.items);
    const ids = event.shiftKey
      ? diarySelectionRange(
          ordered.map((item) => item.id),
          selectionAnchor,
          entry.id,
        )
      : [entry.id];
    if (
      !event.shiftKey ||
      !selectionAnchor ||
      !ordered.some((item) => item.id === selectionAnchor)
    ) {
      selectionAnchor = entry.id;
    }
    void toggle(
      ordered.filter((item) => ids.includes(item.id)),
      true,
      !selected.includes(entry.id),
    );
  }
  async function toggle(
    items: DiaryEntry[],
    reveal = true,
    adding = !allSelected(items),
  ) {
    const rows = [...(timeline?.querySelectorAll<HTMLElement>('.entry') ?? [])];
    const row = adding
      ? rows.find((element) =>
          items.some((item) => item.id === element.dataset.entryId),
        )
      : rows.find(
          (element) =>
            element.getBoundingClientRect().bottom >
            (overviewPanel?.getBoundingClientRect().bottom ?? 0),
        );
    const previousTop = row?.getBoundingClientRect().top;
    const startingSelection = selected.length === 0;
    if (startingSelection) {
      destinationDate = localDay(new Date());
      timeChosen = false;
      editing = '';
    }
    const ids = new Set(selected);
    if (!adding) items.forEach((item) => ids.delete(item.id));
    else items.forEach((item) => ids.add(item.id));
    selected = [...ids];
    if (!selected.length) selectionAnchor = null;
    if (!timeChosen) {
      const item = entries.find((entry) => selected.includes(entry.id));
      destinationTime =
        selected.length === 1 && item ? entryTime(item).slice(0, 5) : '';
    }
    selectionActionsVisible = reveal && selected.length > 0;
    if (reveal)
      await adjustSelectionViewport(
        row,
        previousTop,
        adding,
        startingSelection,
      );
    else await tick();
  }
  async function revealSelection(row: HTMLElement) {
    const previousTop = row.getBoundingClientRect().top;
    selectionActionsVisible = selected.length > 0;
    await adjustSelectionViewport(row, previousTop, true, true);
  }
  async function adjustSelectionViewport(
    row: HTMLElement | undefined,
    previousTop: number | undefined,
    adding: boolean,
    startingSelection: boolean,
  ) {
    await tick();
    // The capped overview has its own scroll area: reveal actions without
    // folding the macros or scrolling the diary itself.
    if (startingSelection && overviewPanel) {
      const actions =
        overviewPanel.querySelector<HTMLElement>('.selection-bar');
      if (
        actions &&
        actions.getBoundingClientRect().bottom >
          overviewPanel.getBoundingClientRect().bottom
      ) {
        overviewPanel.scrollTop +=
          actions.getBoundingClientRect().top -
          overviewPanel.getBoundingClientRect().top -
          12;
      }
    }
    if (!row || previousTop === undefined || !row.isConnected) return;
    const currentTop = row.getBoundingClientRect().top;
    const panelBottom = overviewPanel?.getBoundingClientRect().bottom ?? 0;
    const delta = selectionScrollDelta(
      previousTop,
      currentTop,
      adding ? panelBottom : -8,
    );
    if (Math.abs(delta) > 1) {
      selectionScrolling = true;
      window.scrollBy({ top: delta, behavior: 'instant' });
    }
    parallax();
  }
  async function transfer(copy: boolean) {
    if (!destinationDate || !selected.length) return;
    transferring = true;
    error = '';
    try {
      const items = entries.filter((entry) => selected.includes(entry.id));
      const times = destinationTimes(items, destinationDate, destinationTime);
      await api<void>('/diary/transfer', {
        method: 'POST',
        ...json({
          ids: items.map((item) => item.id),
          ...times[0],
          eaten_ats: times.map((when) => when.eaten_at),
          copy,
        }),
      });
      selected = [];
      await load(date, true);
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not transfer entries';
    } finally {
      transferring = false;
    }
  }
  async function queueCopies() {
    if (
      !destinationDate ||
      !selected.length ||
      transferring ||
      $diaryQueue.busy
    )
      return;
    const items = entries.filter((entry) => selected.includes(entry.id));
    if (!items.length) return;
    const target = `${destinationDate}T${destinationTime}`;
    transferring = true;
    error = '';
    try {
      const drafts = await queuedCopies(items, target, async (foodId) => {
        const detail = await loadFoodDetail(foodId);
        return detail.portions;
      });
      diaryQueue.hydrate(sessionStorage);
      diaryQueue.add(drafts);
      selected = [];
      await goto(
        `/foods?date=${encodeURIComponent(drafts[0].local_date)}${destinationTime ? `&time=${encodeURIComponent(destinationTime)}` : ''}`,
      );
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not queue copied foods';
    } finally {
      transferring = false;
    }
  }
  async function createRecipe() {
    const items = entries.filter((entry) => selected.includes(entry.id));
    if (!items.length || transferring) return;
    transferring = true;
    error = '';
    const cache = new Map<string, Promise<RecipeDetails | null>>();
    const lookup = (foodId: string) => {
      if (!cache.has(foodId))
        cache.set(
          foodId,
          api<RecipeDetails>(`/recipes/${encodeURIComponent(foodId)}`).catch(
            (cause) => {
              if (cause instanceof ApiError && cause.status === 404)
                return null;
              throw cause;
            },
          ),
        );
      return cache.get(foodId)!;
    };
    try {
      const draft = await recipeDraft(items, recipeMode, lookup);
      writeDiaryRecipe(draft);
      await goto('/recipe');
    } catch (cause) {
      error =
        cause instanceof Error
          ? cause.message
          : 'Could not create recipe draft';
    } finally {
      transferring = false;
    }
  }

  // `quiet` refreshes in place (no clearing or spinner) so the scroll position is kept.
  async function load(day: string, quiet = false) {
    selectionAnchor = null;
    const current = ++request;
    error = '';
    if (!quiet) {
      loading = true;
      entries = [];
      selected = [];
      editing = '';
      summary = null;
    }
    try {
      const [diary, today, dates] = await Promise.all([
        api<DiaryEntry[]>(`/diary?date=${day}`),
        api<TodaySummary>(
          `/summary/today${reportQuery({ date: day }, localDay(new Date()))}`,
        ),
        api<string[]>('/diary/dates'),
      ]);
      if (current === request) {
        entries = diary;
        summary = today;
        loggedDates = dates;
        void loadBalances(...monthWindow(day));
      }
      if (quiet && current === request)
        selected = selected.filter((id) =>
          diary.some((entry) => entry.id === id),
        );
    } catch (cause) {
      if (current === request)
        error = cause instanceof Error ? cause.message : 'Could not load diary';
    } finally {
      if (current === request && !quiet) loading = false;
    }
  }

  function selectDay(day: string) {
    if (!day || transferring) return;
    if (day !== date) {
      overviewManual = false;
      overviewFolded = false;
    }
    date = day;
    void load(day);
  }
  onMount(() => {
    const viewport = matchMedia('(max-width: 899.98px)');
    const updateLayout = () => { mobileLayout = viewport.matches; };
    updateLayout();
    viewport.addEventListener('change', updateLayout);
    updateOverview();
    selectDay(
      new URLSearchParams(window.location.search).get('date') ||
        localDay(new Date()),
    );
    void api<DiaryHourPreferences & { week_start: WeekStart }>('/preferences')
      .then((preferences) => {
        weekStart = preferences.week_start;
        desktopHours = preferences.diary_show_all_hours;
        mobileHours = preferences.diary_show_all_hours_mobile ?? desktopHours;
        startHour = preferences.diary_start_hour;
        endHour = preferences.diary_end_hour;
        hourPreferencesReady = true;
      })
      .catch(() => {
        error = 'Could not load week preferences';
      });
    return () => viewport.removeEventListener('change', updateLayout);
  });

  async function edit(entry: DiaryEntry) {
    if (transferring) return;
    const current = ++editRequest;
    if (editing === entry.id) {
      editing = '';
      return;
    }
    editing = entry.id;
    editPortions = [];
    editRecipe = null;
    oneTimeEdit = false;
    editPortion = entry.portion_id;
    editQuantity = entry.quantity;
    try {
      const [detail, recipe] = await Promise.all([
        loadFoodDetail(entry.food_id),
        entry.is_recipe
          ? api<DiaryRecipe>(`/diary/${encodeURIComponent(entry.id)}/recipe`)
          : Promise.resolve(null),
      ]);
      if (editing === entry.id && current === editRequest) {
        editRecipe = recipe;
        editPortions = detail.portions;
        if (
          !portionChoices(detail.portions).some(
            (p) => p.id === entry.portion_id,
          )
        ) {
          const ml = isVolumeOnly(entry.portion_name)
            ? millilitrePortion(detail.portions)
            : undefined;
          editPortion = ml?.id ?? '1g';
          editQuantity = ml ? entry.grams / ml.grams : entry.grams;
        }
      }
    } catch (cause) {
      if (editing === entry.id && current === editRequest) {
        error =
          cause instanceof Error ? cause.message : 'Could not load portions';
        editing = '';
      }
    }
  }

  async function saveAmount(event: SubmitEvent, entry: DiaryEntry) {
    event.preventDefault();
    if (!Number.isFinite(editQuantity) || editQuantity <= 0) return;
    try {
      await api<void>(`/diary/${entry.id}`, {
        method: 'PATCH',
        ...json({
          portion_id: editPortion,
          quantity: editQuantity,
        }),
      });
      if (editing === entry.id) editing = '';
      await load(date, true);
    } catch (cause) {
      error =
        cause instanceof Error ? cause.message : 'Could not update amount';
    }
  }

  const confirmRemoval = (ids: string[]) =>
    confirm(
      `Remove ${ids.length} selected food ${ids.length === 1 ? 'entry' : 'entries'}?`,
    );
  async function removeSelected() {
    const ids = [...selected];
    if (ids.length && confirmRemoval(ids)) await removeEntries(ids);
  }
  // Touch only, on the mobile layout: desktop keeps checkboxes and Remove.
  const swipeDeletes = $derived(mobileLayout && !transferring && !dropHour);
  const swipeDelete = swipeDeleteRows();
  /** Rows that slide with a swiped entry: the rest of its selection. */
  const swipeGroup = (entry: DiaryEntry) => () => {
    const ids = swipeDeleteIds(entry.id, selected);
    const rows = timeline?.querySelectorAll<HTMLElement>('[data-entry-id]');
    return [...(rows ?? [])].filter(
      ({ dataset: { entryId } }) =>
        entryId !== entry.id && ids.includes(entryId ?? ''),
    );
  };
  const swipeDeleteLabel = (entry: DiaryEntry) => {
    const count = swipeDeleteIds(entry.id, selected).length;
    return count > 1 ? `Delete ${count}` : 'Delete';
  };
  /** A swiped row deletes itself, or the whole selection it belongs to. A
   * deep swipe or tapping the revealed Delete is the confirmation; undo is
   * offered instead of a dialog. */
  const removeBySwipe = (entry: DiaryEntry) =>
    removeEntries(swipeDeleteIds(entry.id, selected));
  const errorMessage = (cause: unknown, fallback: string) =>
    cause instanceof Error ? cause.message : fallback;
  /** Deletes entries and offers to undo those that were deleted. */
  async function removeEntries(ids: string[]) {
    transferring = true;
    error = '';
    const results = await Promise.allSettled(
      ids.map((id) => api<void>(`/diary/${id}`, { method: 'DELETE' })),
    );
    const deleted = ids.filter((_, i) => results[i].status === 'fulfilled');
    if (deleted.length) undoable = { ids: deleted, key: ++undoKey };
    const failed = results.find((result) => result.status === 'rejected');
    await load(date, true);
    if (failed)
      error = errorMessage(failed.reason, 'Could not remove selected entries');
    transferring = false;
  }

  // The latest deletion can be undone for 10 s.
  let undoable = $state<{ ids: string[]; key: number } | null>(null);
  let undoKey = 0;
  const entryCount = (count: number) =>
    `${count} food ${count === 1 ? 'entry' : 'entries'}`;
  async function undoRemoval() {
    if (!undoable || transferring) return;
    const { ids } = undoable;
    undoable = null;
    transferring = true;
    error = '';
    let failure = '';
    try {
      await api<void>('/diary/restore', { method: 'POST', ...json({ ids }) });
    } catch (cause) {
      failure = errorMessage(cause, 'Could not undo the deletion');
    }
    await load(date, true);
    error = failure || error;
    transferring = false;
  }

  async function setIncomplete(incomplete: boolean) {
    try {
      await api<void>(
        `/logged-days/${date}`,
        incomplete
          ? {
              method: 'PUT',
              ...json({ complete: false }),
            }
          : { method: 'DELETE' },
      );
      await load(date, true);
    } catch (cause) {
      error = cause instanceof Error ? cause.message : 'Could not update day';
    }
  }

  const show = (value: number | undefined, suffix = '') =>
    value === undefined ? '—' : `${Math.round(value)}${suffix}`;
  // While an amount is being edited, its row previews the unsaved amount.
  const entryNutrients = (entry: DiaryEntry) =>
    editing === entry.id && editPortions.length && !oneTimeEdit
      ? previewNutrients(entry, editPortions, editPortion, editQuantity)
      : entry.nutrients;
</script>

<!-- Two stacked bars on one shared scale: the target on top, consumed below. Consumed runs past the target bar when over. -->
{#snippet meter(fraction: number, label: string, tone?: string)}
  {@const scale = Math.max(1, fraction)}
  <div class="meter" class:over={fraction > 1} style:--tone={tone}>
    <div
      class="bar target"
      title={`${label} target`}
      style:width={`${100 / scale}%`}
    ></div>
    <div
      class="bar consumed"
      role="progressbar"
      aria-label={`${label} consumed`}
      aria-valuemin="0"
      aria-valuemax="100"
      aria-valuenow={Math.round(fraction * 100)}
      aria-valuetext={`${Math.round(fraction * 100)}% of target`}
    >
      <i class="base" style:width={`${(Math.min(1, fraction) / scale) * 100}%`}
      ></i>
      <i class="extra" style:width={`${(overBy(fraction) / scale) * 100}%`}></i>
    </div>
  </div>
{/snippet}

<!-- The day's calories as an arch filling left to right; the figure beneath
     follows the Remaining/Consumed tab. -->
{#snippet arch(fraction: number | undefined, tone?: string)}
  {@const filled = Math.min(1, fraction ?? 0) * 100}
  <div
    class="calorie-arch"
    style:--tone={tone}
    role={fraction === undefined ? undefined : 'progressbar'}
    aria-label={fraction === undefined ? undefined : 'Calories consumed'}
    aria-valuemin={fraction === undefined ? undefined : 0}
    aria-valuemax={fraction === undefined ? undefined : 100}
    aria-valuenow={fraction === undefined
      ? undefined
      : Math.round(fraction * 100)}
    aria-valuetext={fraction === undefined
      ? undefined
      : `${Math.round(fraction * 100)}% of target`}
  >
    <!-- A half circle; pathLength makes the dash a percentage of it. -->
    <svg viewBox="0 0 120 66" aria-hidden="true">
      <path
        class="arch-track"
        d="M 8 60 A 52 52 0 0 1 112 60"
        fill="none"
        stroke-width="11"
        pathLength="100"
      />
      {#if filled > 0}<path
          class="arch-value"
          d="M 8 60 A 52 52 0 0 1 112 60"
          fill="none"
          stroke-width="11"
          pathLength="100"
          stroke-dasharray={`${filled} 100`}
        />{/if}
    </svg>
    <!-- The figure sits in the arch's opening; its size shrinks with its
         length so it never reaches the arch. -->
    <div class="arch-centre">
      <div class="arch-box" style:--chars={show(dailyValues[0]).length}>
        <strong class="hero-number toned">{show(dailyValues[0])}</strong>
        <span class="arch-unit">
          <Flame size={12} strokeWidth={2.25} aria-hidden="true" />
          kcal {totalsView === 'remaining' ? 'left' : 'eaten'}
        </span>
      </div>
    </div>
  </div>
{/snippet}

<svelte:head><title>Diary · Macro Tracker</title></svelte:head>
<svelte:window onscroll={onScroll} onresize={onScroll} />
<main
  class="diary-page"
  use:preserveOverviewScrollRange={{ folded: compactScreen && overviewFolded }}
  use:swipeDays={{
    enabled: !!date && !transferring,
    navigate: (direction) => selectDay(moveDay(date, direction)),
    // Leftward swipes on foods delete them instead of moving forward a day;
    // swipes on a row that is open or settling only move that row.
    claimed: (direction, start) => {
      const row = start.closest('[data-entry-id]');
      return (
        swipeDeletes &&
        !!row &&
        (direction === 1 || row.hasAttribute('data-swipe'))
      );
    },
  }}
>
  <AppHeader title="Diary" {date} />
  {#if date}
    <DiaryCalendar
      {date}
      start={weekStart}
      {loggedDates}
      {tones}
      onSelect={selectDay}
      onRange={loadBalances}
    />
    <!-- One persisted preference controls both responsive diary layouts. -->
    <button
      class="quiet diary-hours-toggle"
      type="button"
      aria-pressed={showAllHours}
      aria-controls="diary-timeline"
      title="Show or hide empty hours in your saved display range"
      disabled={!hourPreferencesReady || savingHours || transferring || !!dropHour}
      onclick={toggleEmptyHours}
    >{savingHours ? 'Saving…' : showAllHours ? 'Hide empty hours' : 'Show empty hours'}</button>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if loading}<p aria-live="polite">Loading…</p>{/if}
    {#if summary}
      <div
        bind:this={overviewMarker}
        class="overview-marker"
        aria-hidden="true"
      ></div>
      <section
        bind:this={overviewPanel}
        class="card overview"
        class:folded={overviewFolded}
        aria-label="Daily totals"
      >
        <div class="overview-toggle">
          <button
            class="quiet caret-toggle"
            aria-expanded={!overviewFolded}
            aria-controls="daily-overview-details"
            aria-label={overviewFolded
              ? 'Expand macro overview'
              : 'Collapse macro overview'}
            onclick={toggleOverview}
          >
            {#if overviewFolded}<ChevronDown
                size={20}
                aria-hidden="true"
              />{:else}<ChevronUp size={20} aria-hidden="true" />{/if}
          </button>
        </div>
        <div
          class="compact-progress"
          aria-hidden={!overviewFolded}
          inert={!overviewFolded}
        >
          <div class="compact-bars">
            {#if progress[0] !== undefined}<div class="energy">
                {@render meter(progress[0], 'Calories', caloriesTone)}
              </div>{/if}
            {#each macroRows as macro (macro.name)}
              {#if progress[macro.index] !== undefined}<div class={macro.cls}>
                  {@render meter(progress[macro.index]!, macro.name)}
                </div>{/if}
            {/each}
          </div>
        </div>
        <div
          id="daily-overview-details"
          class="overview-details"
          inert={compactScreen && overviewFolded}
        >
          <div class="overview-details-inner">
            <div class="tabs" role="tablist" aria-label="Daily nutrition">
              <button
                role="tab"
                aria-selected={totalsView === 'remaining'}
                onclick={() => (totalsView = 'remaining')}>Remaining</button
              >
              <button
                role="tab"
                aria-selected={totalsView === 'consumed'}
                onclick={() => (totalsView = 'consumed')}>Consumed</button
              >
            </div>
            <div
              role="tabpanel"
              aria-label={totalsView === 'remaining'
                ? 'Remaining nutrition'
                : 'Consumed nutrition'}
            >
              <div class="overview-hero">
                <div class="energy">
                  {@render arch(progress[0], caloriesTone)}
                  <p class="calorie-target">
                    {summary.target
                      ? `of ${show(summary.target.calories)} kcal target`
                      : 'No calorie target'}
                  </p>
                </div>
                <div class="macro-bars">
                  {#each macroRows as macro (macro.name)}
                    <div class={`macro ${macro.cls}`}>
                      <div class="macro-head">
                        <macro.icon
                          size={18}
                          strokeWidth={1.75}
                          aria-hidden="true"
                        />
                        <span class="label">{macro.name}</span>
                      </div>
                      <span class="macro-value"
                        >{show(dailyValues[macro.index], ' g')}{totalsView ===
                          'remaining' && summary.target
                          ? ' left'
                          : ''}</span
                      >
                      {#if progress[macro.index] !== undefined}
                        {@render meter(progress[macro.index]!, macro.name)}
                        <span class="macro-sub"
                          >{show(consumedValues[macro.index], ' g')} of {show(
                            summary.target?.[
                              ['', 'protein_g', 'carbohydrate_g', 'fat_g'][
                                macro.index
                              ] as 'protein_g'
                            ],
                            ' g',
                          )}{progress[macro.index]! > 1
                            ? ` \u00b7 ${show((progress[macro.index]! - 1) * (summary.target?.[['', 'protein_g', 'carbohydrate_g', 'fat_g'][macro.index] as 'protein_g'] ?? 0), ' g')} over`
                            : ''}</span
                        >
                      {/if}
                    </div>
                  {/each}
                </div>
              </div>
              {#if totalsView === 'remaining' && !summary.target}<small
                  >Add a profile and weigh-in to estimate maintenance targets,
                  or start a program with a confirmed prior.</small
                >{/if}
            </div>
            {#if summary.diary.entry_count > 0 && date <= localDay(new Date())}
              <button
                class="quiet"
                onclick={() => setIncomplete(!summary!.diary.incomplete)}
              >
                {summary.diary.incomplete
                  ? 'Marked incomplete · Undo'
                  : 'Mark day incomplete'}
              </button>
            {/if}
          </div>
        </div>
        {#if selected.length && selectionActionsVisible}
          <div
            class="selection-bar"
            role="group"
            aria-label="Selected food actions"
          >
            <div class="selection-heading">
              <strong>{selected.length} selected</strong>
              <button
                class="quiet caret-toggle"
                aria-expanded={!actionsFolded}
                aria-controls="selected-food-action-details"
                aria-label={actionsFolded
                  ? 'Expand selected food actions'
                  : 'Collapse selected food actions'}
                onclick={() => (actionsFolded = !actionsFolded)}
              >
                {#if actionsFolded}<ChevronDown
                    size={20}
                    aria-hidden="true"
                  />{:else}<ChevronUp size={20} aria-hidden="true" />{/if}
              </button>
            </div>
            <div
              id="selected-food-action-details"
              class="selection-details"
              class:folded={actionsFolded}
              inert={actionsFolded}
            >
              <div class="selection-details-inner">
                <div class="copy-actions">
                  <input
                    type="date"
                    aria-label="Destination date"
                    bind:value={destinationDate}
                    disabled={transferring}
                  />
                  <span class="destination-time" class:empty={!destinationTime}>
                    <input
                      type="time"
                      aria-label="Destination time (blank preserves original times)"
                      bind:value={destinationTime}
                      disabled={transferring}
                      oninput={() => {
                        timeChosen = true;
                      }}
                    />
                    {#if !destinationTime}<span
                        class="time-placeholder"
                        aria-hidden="true">--:--</span
                      >{/if}
                  </span>
                  <button
                    disabled={transferring || !destinationDate}
                    onclick={() => transfer(true)}>Copy</button
                  >
                  <button
                    disabled={transferring ||
                      $diaryQueue.busy ||
                      !destinationDate}
                    onclick={queueCopies}>Queue copies</button
                  >
                </div>
                <div class="selected-actions">
                  <button
                    class="unselect-items"
                    disabled={transferring}
                    onclick={() =>
                      toggle(
                        entries.filter((entry) => selected.includes(entry.id)),
                      )}>Unselect items</button
                  >
                  <button
                    disabled={transferring || !destinationDate}
                    onclick={() => transfer(false)}>Reassign</button
                  >
                  <button disabled={transferring} onclick={createRecipe}
                    >Create recipe</button
                  >
                  {#if shareItems.length}<ShareItems
                      items={shareItems}
                      disabled={transferring}
                    />{/if}
                  <button
                    class="selection-remove danger"
                    type="button"
                    aria-label="Remove selected diary entries"
                    title="Remove selected diary entries"
                    disabled={transferring}
                    onclick={removeSelected}
                    ><Trash2
                      size={18}
                      strokeWidth={1.5}
                      aria-hidden="true"
                    /></button
                  >
                </div>
                {#if entries.some((entry) => selected.includes(entry.id) && entry.is_recipe)}
                  <label
                    >Recipes in the new recipe
                    <select bind:value={recipeMode} disabled={transferring}>
                      <option value="whole"
                        >Keep each recipe as a single ingredient</option
                      >
                      <option value="ingredients"
                        >Expand recipes into their ingredients</option
                      >
                    </select>
                  </label>
                {/if}
              </div>
            </div>
          </div>
        {/if}
      </section>
    {/if}
    <DiaryQueue {date} onLogged={() => load(date, true)} />
    <section aria-label="Food entries" class="timeline" id="diary-timeline" bind:this={timeline}>
      <h2>Foods</h2>
      {#if !loading && entries.length === 0}<p>
          No foods logged on this day.
        </p>{/if}
      {#if entries.length}
        <label
          ><input
            type="checkbox"
            checked={allSelected(entries)}
            onchange={() => toggle(entries)}
          /> Select whole day</label
        >
      {/if}
      {#each groups as group (group.hour)}
        {@const emptyHour = isEmptyHour(group)}
        <section
          aria-label={`${group.hour}:00 food entries`}
          class="hour-block"
          class:empty-hour={emptyHour}
          class:drop-target={dropHour === group.hour}
        >
          <div class="hour-label" aria-hidden="true">{group.hour}:00</div>
          <!-- The hour button provides keyboard selection; touch starts with a hold. -->
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <header
            class="hour-header"
            style:align-self={emptyHour ? 'start' : undefined}
            class:selected={allSelected(group.items)}
            use:holdItems={{ items: group.items, draggable: false }}
            onclick={(event) => clickHour(event, group.items)}
          >
            <label class="desktop-selection"
              ><input
                type="checkbox"
                checked={allSelected(group.items)}
                disabled={transferring || !group.items.length}
                onchange={() => toggle(group.items)}
                aria-label={`Select all entries at ${group.hour}:00`}
              /></label
            >
            <button
              class="hour-select"
              aria-label={`Select all entries at ${group.hour}:00`}
              aria-pressed={allSelected(group.items)}
              disabled={transferring || !group.items.length}
            >
              <span class="hour-header-time">{group.hour}:00</span><span
                class="label">Select hour</span
              >
            </button>
            <span class="hour-separator" aria-hidden="true"></span>
            {#if !emptyHour}
              <MacroSummary
                values={{
                  energy: group.totals[0],
                  protein: group.totals[1],
                  carbohydrate: group.totals[2],
                  fat: group.totals[3],
                }}
              />
            {/if}
            <AddMenu
              {date}
              time={`${group.hour}:00`}
              compact
              foodOnly
              label={`Add items at ${group.hour}:00`}
            />
          </header>
          <!-- The action measures this list, not the header; empty lists need
               a real drop rectangle, without placeholder food records. -->
          <ul
            class="diary-drop-zone"
            style="min-height: 2.75rem"
            aria-label={`Drag selected foods at ${group.hour}:00`}
            use:dragHandleZone={{
              items: group.items,
              type: 'diary-entry',
              useCursorForDetection: true,
              flipDurationMs: 150,
              // A fallback shadow stays in the DOM for outside-drop recovery,
              // but is hidden while away: do not morph/animate to that hidden row.
              morphDisabled: group.previewOutside,
              dropAnimationDisabled: group.previewOutside,
              dropTargetStyle: {},
              dragDisabled: transferring || !selected.length,
              delayTouchStart: selectionHoldMs,
            }}
            onconsider={(event) => considerDrop(group.hour, event)}
            onfinalize={(event) => finalizeDrop(group.hour, event)}
          >
            {#each group.items as entry (entry.id)}
              <!-- Row and food-name clicks select in selection mode, otherwise edit. -->
              <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
              <li
                class="entry"
                class:away-shadow={group.previewOutside && isShadowEntry(entry)}
                data-entry-id={entry.id}
                class:selected={selected.includes(entry.id)}
                aria-label={entry.food_name}
                use:holdItems={{ items: [entry], draggable: true }}
                use:swipeDelete={{
                  enabled: swipeDeletes,
                  group: swipeGroup(entry),
                  remove: () => removeBySwipe(entry),
                }}
                onmousedown={(event) => startMouseDrag(event, entry)}
                onclick={(event) => clickRow(event, entry)}
              >
                <!-- Touch-only: revealed by swiping; keyboard users have Remove. -->
                <button
                  type="button"
                  class="swipe-delete"
                  data-swipe-confirm
                  tabindex="-1"
                  aria-hidden="true"
                  ><Trash2 size={18} aria-hidden="true" />{swipeDeleteLabel(
                    entry,
                  )}</button
                >
                {#if selected.includes(entry.id)}
                  <!-- No visible grip/spacer; retain a keyboard-accessible move action. -->
                  <span
                    class="diary-drag-start sr-only"
                    use:dragHandle
                    role="button"
                    tabindex="0"
                    aria-disabled={transferring}
                    aria-label={`Move selected foods using ${entry.food_name}`}
                    >Move selected foods</span
                  >
                {/if}
                <label class="desktop-selection"
                  ><input
                    type="checkbox"
                    checked={selected.includes(entry.id)}
                    disabled={transferring}
                    onclick={(event) => clickEntryCheckbox(event, entry)}
                    aria-label={`Select ${entry.food_name} at ${new Date(entry.eaten_at).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit', timeZone: entry.time_zone })}`}
                  /></label
                >
                <div class="entry-body">
                  <button
                    class="entry-name"
                    aria-label={hasSelection
                      ? `Select ${entry.food_name}`
                      : `Edit amount of ${entry.food_name}`}
                    aria-pressed={hasSelection
                      ? selected.includes(entry.id)
                      : undefined}
                    aria-expanded={editing === entry.id}
                    aria-controls={editing === entry.id && editPortions.length
                      ? `edit-${entry.id}`
                      : undefined}
                    disabled={transferring}
                    onclick={(event) => activateEntry(entry, event)}
                    >{entry.food_name}</button
                  >
                  {#if entry.recipe_modified}<small>One-time recipe edit</small
                    >{/if}
                  {#if entry.brand}<small>{entry.brand}</small>{/if}
                  <small
                    >{entry.portion_id === '1oz'
                      ? `${Number(entry.quantity.toFixed(2))} oz`
                      : /^1\s*mL$/i.test(entry.portion_name)
                        ? `${Number(entry.quantity.toFixed(2))} mL`
                        : entry.portion_id === '1g' ||
                            entry.portion_id === '100g' ||
                            isMassOnly(entry.portion_name)
                          ? `${Number(entry.grams.toFixed(2))} g`
                          : `${entry.quantity} × ${entry.portion_name}`} · {new Date(
                      entry.eaten_at,
                    ).toLocaleTimeString([], {
                      hour: 'numeric',
                      minute: '2-digit',
                      timeZone: entry.time_zone,
                    })}</small
                  >
                  <span class="chips">
                    <span class="macro-chip protein"
                      ><Drumstick
                        size={13}
                        strokeWidth={1.5}
                        aria-hidden="true"
                      /><b>{show(amount(entryNutrients(entry), 'protein'), ' g')}</b
                      ><span class="sr-only"> protein</span></span
                    >
                    <span class="macro-chip carbs"
                      ><Wheat
                        size={13}
                        strokeWidth={1.5}
                        aria-hidden="true"
                      /><b
                        >{show(
                          amount(entryNutrients(entry), 'carbohydrate'),
                          ' g',
                        )}</b
                      ><span class="sr-only"> carbs</span></span
                    >
                    <span class="macro-chip fat"
                      ><Droplet
                        size={13}
                        strokeWidth={1.5}
                        aria-hidden="true"
                      /><b>{show(amount(entryNutrients(entry), 'fat'), ' g')}</b><span
                        class="sr-only"
                      >
                        fat</span
                      ></span
                    >
                  </span>
                </div>
                <div class="entry-actions">
                  <span class="entry-kcal"
                    >{show(amount(entryNutrients(entry), 'energy'))}
                    <small>kcal</small></span
                  >
                </div>
                {#if editing === entry.id && !editPortions.length}<small
                    role="status">Loading serving options…</small
                  >{/if}
                {#if editing === entry.id && editPortions.length}
                  <form
                    id={`edit-${entry.id}`}
                    class="edit-form"
                    onsubmit={(event) => saveAmount(event, entry)}
                  >
                    {#if !oneTimeEdit}<PortionPicker
                        portions={editPortions}
                        bind:portionId={editPortion}
                        bind:quantity={editQuantity}
                      />{/if}
                    <div class="amount-actions">
                      {#if !oneTimeEdit}<button
                          class="action compact-save"
                          type="submit">Save amount</button
                        >{/if}
                      <button
                        class="quiet"
                        type="button"
                        onclick={() => (editing = '')}>Cancel</button
                      >
                      {#if editRecipe}
                        <a
                          class="quiet"
                          href={`/recipe?edit=${encodeURIComponent(editRecipe.original_food_id)}`}
                          >Edit Library recipe</a
                        >
                        <button
                          class="quiet"
                          type="button"
                          disabled={!editRecipe.recipe.ingredients.length}
                          aria-expanded={oneTimeEdit}
                          onclick={() => (oneTimeEdit = !oneTimeEdit)}
                          >One-time edit</button
                        >
                      {/if}
                    </div>
                  </form>
                  {#if oneTimeEdit && editRecipe}
                    {#key entry.id}
                      <DiaryRecipeEdit
                        entryId={entry.id}
                        detail={editRecipe}
                        onSaved={() => {
                          if (editing === entry.id) editing = '';
                          void load(date, true);
                        }}
                        onCancel={() => (oneTimeEdit = false)}
                      />
                    {/key}
                  {/if}
                {/if}
              </li>
            {/each}
          </ul>
        </section>
      {/each}
    </section>
  {/if}
  {#if undoable}
    {#key undoable.key}
      <UndoButton
        message={`Deleted ${entryCount(undoable.ids.length)}`}
        disabled={transferring}
        onUndo={undoRemoval}
        onExpire={() => (undoable = null)}
      />
    {/key}
  {/if}
</main>
