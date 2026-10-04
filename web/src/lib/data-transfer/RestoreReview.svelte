<script lang="ts">
  import type { Choice, RestoreReport } from './data-transfer';
  let {
    report,
    choices = $bindable({}),
    defaultChoice = $bindable(''),
    busy = false,
    action = 'Restore',
    onconfirm,
    oncancel,
  }: {
    report: RestoreReport;
    choices?: Record<string, Choice>;
    defaultChoice?: Choice | '';
    busy?: boolean;
    action?: string;
    onconfirm: () => void;
    oncancel: () => void;
  } = $props();
  const undecided = $derived(
    defaultChoice
      ? 0
      : report.conflict_total -
          report.conflicts.filter((c) => choices[c.id]).length,
  );
  const show = (value: unknown) => (value == null ? '—' : String(value));
  function setAll(choice: Choice) {
    defaultChoice = choice;
    choices = {};
  }
</script>

<section class="card" aria-label={`${action} review`}>
  <h2>Review {action.toLowerCase()}</h2>
  <div class="table-scroll">
    <table>
      <thead
        ><tr
          ><th>Table</th><th>New</th><th>Identical (skipped)</th><th
            >Conflicts</th
          ></tr
        ></thead
      >
      <tbody>
        {#each Object.entries(report.tables).filter(([, t]) => t.new + t.identical + t.kept + t.replaced + t.skipped > 0) as [name, t]}
          <tr
            ><td>{name}</td><td>{t.new}</td><td>{t.identical}</td><td
              >{t.kept + t.replaced}</td
            ></tr
          >
        {/each}
      </tbody>
    </table>
  </div>
  {#if report.conflict_total === 0}
    <p>No conflicts. New rows can be merged without replacing existing data.</p>
  {:else}
    <h3>{report.conflict_total} conflicts</h3>
    <p>
      <strong>Keep existing</strong> leaves current records alone;
      <strong>Use incoming</strong> replaces matching records. Nothing is deleted
      merely because it is absent from the file. Other users' records and shared catalogue
      matches cannot be replaced.
    </p>
    <p>
      <button
        class="quiet"
        disabled={busy}
        class:selected={defaultChoice === 'keep'}
        onclick={() => setAll('keep')}>Keep existing for all</button
      >
      <button
        class="quiet"
        disabled={busy}
        class:selected={defaultChoice === 'replace'}
        onclick={() => setAll('replace')}>Use incoming for all</button
      >
      {#if defaultChoice}<button
          class="quiet"
          disabled={busy}
          onclick={() => {
            defaultChoice = '';
          }}>Decide individually</button
        >{/if}
    </p>
    {#if report.conflicts.length < report.conflict_total}
      <p>
        Showing the first {report.conflicts.length} of {report.conflict_total}.
        Choose a bulk option to cover the rest.
      </p>
    {/if}
    <div class="table-scroll">
      <table>
        <thead
          ><tr
            ><th>Record</th><th>Field</th><th>Existing</th><th>Incoming</th><th
              >Decision</th
            ></tr
          ></thead
        >
        <tbody>
          {#each report.conflicts as conflict (conflict.id)}
            {#each conflict.differing.length ? conflict.differing : ['id (already in use)'] as field, i}
              <tr>
                {#if i === 0}<td
                    rowspan={Math.max(1, conflict.differing.length)}
                    >{conflict.label}</td
                  >{/if}
                <td>{field}</td><td>{show(conflict.existing[field])}</td><td
                  >{show(conflict.incoming[field])}</td
                >
                {#if i === 0}
                  <td rowspan={Math.max(1, conflict.differing.length)}>
                    <select
                      aria-label={`Decision for ${conflict.label}`}
                      disabled={busy || !!defaultChoice}
                      value={(defaultChoice === 'replace' &&
                      !conflict.replaceable
                        ? 'keep'
                        : defaultChoice) ||
                        choices[conflict.id] ||
                        ''}
                      onchange={(e) => {
                        const v = e.currentTarget.value as Choice | '';
                        if (v) choices[conflict.id] = v;
                        else delete choices[conflict.id];
                      }}
                    >
                      <option value="">Review required…</option><option
                        value="keep">Keep existing</option
                      >
                      {#if conflict.replaceable}<option value="replace"
                          >Use incoming</option
                        >{/if}
                    </select>
                  </td>
                {/if}
              </tr>
            {/each}
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
  {#if undecided > 0}<p role="status">
      {undecided} conflicts still need a decision.
    </p>{/if}
  <button class="action" disabled={busy || undecided > 0} onclick={onconfirm}
    >{action}…</button
  >
  <button class="quiet" disabled={busy} onclick={oncancel}>Cancel</button>
</section>
