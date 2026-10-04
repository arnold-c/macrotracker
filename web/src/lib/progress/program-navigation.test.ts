import { describe, expect, it } from 'vitest';
import goals from '../../routes/goals/+page.svelte?raw';
import create from '../../routes/programs/new/+page.svelte?raw';
import archived from '../../routes/programs/[id]/+page.svelte?raw';
import dashboard from './ProgramDashboard.svelte?raw';

describe('program navigation', () => {
  it('defaults to the shared current dashboard and offers a separate history view', () => {
    expect(goals).toContain("page.url.searchParams.get('view') === 'programs'");
    expect(goals).toContain("page.url.hash === '#programs'");
    expect(goals).toContain('{#if history}');
    expect(goals).toContain('<ProgramList />');
    expect(goals).toContain('<ProgramDashboard />');
    expect(goals).not.toContain('<form');
    expect(dashboard).toContain('currentProgramReport(date)');
  });
  it('opens program creation through an accessible plus link and returns to the dashboard', () => {
    expect(goals.replace(/\s+/g, ' ')).toContain(
      'href="/programs/new" aria-label="Start a new program"',
    );
    expect(create).toContain("await api('/goal'");
    expect(create).toContain("await goto('/goals')");
    expect(create).toContain('disabled={loading || saving}');
  });
  it('shares dashboard rendering with history while keeping projections ongoing-only', () => {
    expect(archived).toContain('<ProgramDashboard id={page.params.id} />');
    expect(dashboard).toContain('summary.ended_on === null && projection');
    expect(dashboard).toContain('<EditProgramTarget');
    expect(dashboard).toContain('<WeightGoalSummary');
    expect(dashboard).toContain('bind:sharedWindow');
  });
});
