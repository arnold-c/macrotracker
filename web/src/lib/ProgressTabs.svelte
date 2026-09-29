<script lang="ts">
  let { current }: { current: 'overview' | 'weight' | 'expenditure' | 'balance' | 'programs' } = $props();
</script>

<nav class="report-tabs" aria-label="Progress reports">
  <a href="/" aria-current={current === 'overview' ? 'page' : undefined}>Overview</a>
  <a href="/weight" aria-current={current === 'weight' ? 'page' : undefined}>Weight</a>
  <a href="/expenditure" aria-current={current === 'expenditure' ? 'page' : undefined}>Expenditure</a>
  <a href="/balance" aria-current={current === 'balance' ? 'page' : undefined}>Calorie balance</a>
  <a href="/programs" aria-current={current === 'programs' ? 'page' : undefined}>Programs</a>
</nav>
