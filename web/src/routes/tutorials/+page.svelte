<script lang="ts">
  import AppHeader from '$lib/ui/AppHeader.svelte';
  import { page } from '$app/state';
  let topic = $derived(page.params.topic);
</script>

<svelte:head><title>Tutorials · Fitness Tracker</title></svelte:head>
<main>
  <AppHeader title="Tutorials" />
  <nav class="report-tabs" aria-label="Tutorial topics">
    <a href="/tutorials/diary">Diary</a><a href="/tutorials/foods"
      >Finding foods</a
    ><a href="/tutorials/programs">Goals &amp; check-ins</a>
  </nav>
  {#if !topic || topic === 'diary'}
    <section class="card" id="diary">
      <h2>Log and edit your diary</h2>
      <ol>
        <li>
          Choose the date and meal time, then use Add → Add food to diary.
        </li>
        <li>
          Select a food, choose its serving and amount, then Log it immediately
          or Queue it for review.
        </li>
        <li>
          Queued items are not logged. They stay in this browser tab for the
          chosen date; review amounts and log the queue when ready.
        </li>
        <li>
          Tap a diary food to edit its amount. Tap it again or Cancel to close
          without saving. On touch devices, focusing an amount selects it for
          replacement.
        </li>
        <li>
          Hold a diary food or hour header to start selecting, then tap foods or
          hours to toggle selection. Release a stationary hold to show
          selected-food actions; any drag movement keeps them hidden, even if
          you return to the starting position.
        </li>
        <li>
          To move a food, keep holding and drag it to another hour without
          lifting your finger.
        </li>
        <li>
          Copy leaves the source entries unchanged; Queue copies stages them for
          review using current food nutrition.
        </li>
        <li>
          When copying, leave the destination time unset to preserve each item's
          original time, or choose a time to apply to all items.
        </li>
      </ol>
      <p>
        Today's log is provisional and contributes to expenditure inference
        after today. Missing or incomplete days are not treated as zero intake.
        If you will not finish logging a day, including today, use Mark day
        incomplete in the diary summary so it is excluded.
      </p>
      <a href="/diary">Open diary</a>
    </section>
  {/if}
  {#if !topic || topic === 'foods'}
    <section class="card" id="foods">
      <h2>Find and review foods</h2>
      <p>
        Food sources can be enabled and ordered with the arrows in Food sources.
        These choices are saved on this device. Search matches require calories,
        protein, carbs and fat; explicit zero values are valid.
      </p>
      <p>
        Set your meal time before choosing a food. Frequently used foods at a
        similar time rank higher and the most recent nearby quantity and serving
        are restored.
      </p>
      <p>
        AI recommendations use the configured food-classifier model and never
        log foods automatically. Describe food suggests matches and amounts;
        review every included item and replace incorrect matches before logging.
      </p>
      <p>
        Replacing a logged food preserves the entry's date and time. Barcode
        corrections create your own food and are offered first on later scans.
        Always verify catalogue nutrition against the product label.
      </p>
      <p>
        Recipe entry edits create a hidden variant for that entry only; they do
        not change the Library recipe. Creating a recipe from selected diary
        foods can retain nested recipes or expand their ingredients.
      </p>
      <a href="/foods">Find food</a>
    </section>
  {/if}
  {#if !topic || topic === 'programs'}
    <section class="card" id="programs">
      <h2>Programs and weekly check-ins</h2>
      <p>
        Set your profile and first day of the week in Settings → User. Add a
        weigh-in to seed expenditure estimates.
      </p>
      <p>
        Starting a program closes the previous program on the preceding day and
        resets inference only from the new start date. Earlier programs,
        estimates and check-ins remain available in program dashboards and
        reports.
      </p>
      <p>
        Use a negative weekly weight-change rate for loss, zero for maintenance,
        or a positive rate for gain. The start must be after the current
        program's start.
      </p>
      <p>
        The starting expenditure prior is a normal distribution. A formula
        suggestion uses your profile and the most recent weigh-in on or before
        the start date. Review the mean and standard deviation before saving.
      </p>
      <p>
        The check-in reminder follows your configured week start. Checking in
        later in the week uses the program active today and evidence through
        yesterday, including recent weigh-ins recorded this week. A program
        starting today uses its confirmed expenditure prior. Gaps in calorie
        logging stay unknown, not zero. Accept the suggested calorie and macro
        targets, or reject them to keep your current targets for the week.
        Either way the targets are saved for that program and week without
        changing earlier programs' targets, and the check-in page lists every
        past decision with how the suggestion differed.
      </p>
      <a href="/check-in">Weekly check-in</a>
    </section>
  {/if}
</main>
