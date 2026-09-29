<script lang="ts">
  let { current }: { current: 'overview' | 'weight' | 'expenditure' } = $props();
</script>

<nav class="report-tabs" aria-label="Progress reports">
  <a href="/progress" aria-current={current === 'overview' ? 'page' : undefined}>Overview</a>
  <a href="/weight" aria-current={current === 'weight' ? 'page' : undefined}>Weight</a>
  <a href="/expenditure" aria-current={current === 'expenditure' ? 'page' : undefined}>Expenditure</a>
</nav>
