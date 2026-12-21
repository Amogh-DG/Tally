<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { get_settings, get_todos, update_settings, type BlockRule, type Todo } from '../../app/api';
  import { focus, focusMinutes, focusStats, secsLeft, startFocus, stopFocus } from '../../app/focus';
  import { byDue, errorText, formatCountdown } from '../../app/logic';
  import { formatDuration } from '../daily/utils';

  let minutes = $focusMinutes;
  let tasks: Todo[] = [];
  let taskId = '';
  let focusError = '';

  /** null until the settings are loaded, so a failed load cannot wipe the list. */
  let rules: BlockRule[] | null = null;
  let rulesForm: HTMLFormElement;
  let newPattern = '';
  let newLimit: number | null = null;
  let rulesError = '';
  let rulesSaved = false;

  onMount(() => {
    get_todos().then(
      (list) => (tasks = list.filter((t) => !t.done_at).sort(byDue)),
      (err) => (focusError = `Your tasks could not be loaded: ${errorText(err)}`)
    );
    loadRules();
  });

  async function start() {
    focusError = '';
    try {
      await startFocus(minutes, tasks.find((t) => t.id === taskId) ?? null);
      focusMinutes.set(minutes);
    } catch (err) {
      focusError = `The session did not start: ${errorText(err)}`;
    }
  }

  async function stop() {
    focusError = '';
    try {
      await stopFocus();
    } catch (err) {
      focusError = `The session did not stop: ${errorText(err)}`;
    }
  }

  async function loadRules() {
    rulesError = '';
    try {
      rules = (await get_settings()).block_rules;
    } catch (err) {
      rulesError = `The block list could not be loaded: ${errorText(err)}`;
    }
  }

  async function saveRules() {
    rulesSaved = false;
    if (!rules || !rulesForm.reportValidity()) return;
    rulesError = '';
    try {
      await update_settings({
        block_rules: rules.map((r) => ({ ...r, pattern: r.pattern.trim() }))
      });
      rulesSaved = true;
    } catch (err) {
      rulesError = `The block list was not saved: ${errorText(err)}`;
    }
  }

  async function addRule() {
    if (!rules || !newPattern.trim()) return;
    rules = [...rules, { pattern: newPattern.trim(), daily_limit_mins: newLimit }];
    newPattern = '';
    newLimit = null;
    await tick();
    saveRules();
  }

  async function removeRule(index: number) {
    rules = (rules ?? []).filter((_, i) => i !== index);
    await tick();
    saveRules();
  }

  function clockTime(iso: string): string {
    return new Date(iso).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
  }
</script>

<div class="page">
  <header>
    <h1 class="view-title">Focus</h1>
    <p class="view-subtitle">Work on one thing for a set time. Apps and sites on the block list are blocked.</p>
  </header>

  {#if focusError}
    <div class="banner error" role="alert">{focusError}</div>
  {/if}

  <section class="card-section">
    {#if $focus && $secsLeft > 0}
      <div class="running">
        <div>
          <p class="countdown" role="timer">{formatCountdown($secsLeft)}</p>
          <p class="card-description">
            {$focus.task_title ?? 'Focus session'}, ends at {clockTime($focus.ends_at)}
          </p>
        </div>
        <button type="button" class="btn" on:click={stop}>Stop session</button>
      </div>
    {:else}
      <form class="start" on:submit|preventDefault={start}>
        <div class="field-row">
          <label class="field-group">
            <span class="field-label">Minutes</span>
            <input class="text-input number" type="number" required min="1" max="480" bind:value={minutes} />
          </label>
          <div class="preset-chips">
            {#each [25, 45, 90] as preset}
              <button
                type="button"
                class="chip-btn"
                class:selected={minutes === preset}
                aria-pressed={minutes === preset}
                on:click={() => (minutes = preset)}
              >
                {preset} min
              </button>
            {/each}
          </div>
        </div>
        <div class="field-row">
          <label class="field-group grow">
            <span class="field-label">Task (optional)</span>
            <select class="text-input" bind:value={taskId}>
              <option value="">No task</option>
              {#each tasks as task (task.id)}
                <option value={task.id}>{task.title}</option>
              {/each}
            </select>
          </label>
          <button type="submit" class="btn primary">Start session</button>
        </div>
      </form>
    {/if}

    <p class="today">
      {#if $focusStats.stats}
        Focused today: <strong>{formatDuration($focusStats.stats.today_secs)}</strong>
      {:else if $focusStats.error}
        <span class="field-error">Focused time could not be loaded: {$focusStats.error}</span>
      {/if}
    </p>
  </section>

  <section class="card-section">
    <div>
      <h2 class="card-title">Block list</h2>
      <p class="card-description">
        Every entry is blocked during focus sessions. An entry with a daily limit is also blocked once
        the limit is used up (0 means always).
      </p>
      <p class="card-description">
        An entry matches the app name, the window title or the site, so a short word can match too much.
      </p>
    </div>

    {#if rulesError}
      <div class="banner error" role="alert">
        <span>{rulesError}</span>
        {#if !rules}
          <button type="button" class="btn small" on:click={loadRules}>Try again</button>
        {/if}
      </div>
    {/if}

    {#if rules}
      <form class="rules" bind:this={rulesForm} on:change={saveRules} on:submit|preventDefault>
        {#each rules as rule, i}
          <div class="field-row rule">
            <input
              class="text-input pattern"
              type="text"
              required
              pattern=".*\S.*"
              title="An app name, a word from the title or a site"
              aria-label="Entry {i + 1}"
              bind:value={rule.pattern}
            />
            <label class="limit field-hint">
              <input
                class="text-input number"
                type="number"
                min="0"
                max="1440"
                placeholder="No limit"
                aria-label="Daily limit for {rule.pattern} in minutes"
                bind:value={rule.daily_limit_mins}
              />
              min a day
            </label>
            <button type="button" class="btn small" aria-label="Remove {rule.pattern}" on:click={() => removeRule(i)}>
              Remove
            </button>
          </div>
        {:else}
          <p class="field-hint">Nothing is blocked yet.</p>
        {/each}
      </form>

      <form class="field-row new-rule" on:submit|preventDefault={addRule}>
        <label class="field-group grow">
          <span class="field-label">App, title or site</span>
          <input class="text-input" type="text" required placeholder="youtube.com" bind:value={newPattern} />
        </label>
        <label class="field-group">
          <span class="field-label">Daily limit in minutes (optional)</span>
          <input class="text-input" type="number" min="0" max="1440" placeholder="No limit" bind:value={newLimit} />
        </label>
        <button type="submit" class="btn">Add to list</button>
      </form>
      <span class="field-hint" role="status">{rulesSaved ? 'Block list saved.' : ''}</span>
    {/if}
  </section>
</div>

<style>
  .running {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
  }

  .countdown {
    margin: 0;
    font-size: 3.2rem;
    font-weight: 600;
    line-height: 1.1;
    font-variant-numeric: tabular-nums;
  }

  .start,
  .rules {
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .rules {
    gap: 0.5rem;
  }

  .preset-chips {
    padding-bottom: 0.3rem;
  }

  .number {
    width: 100px;
  }

  .today {
    margin: 0;
    font-size: 0.9rem;
    color: var(--text-secondary);
  }

  .today strong {
    color: var(--text-primary);
  }

  .rule {
    align-items: center;
  }

  .pattern {
    flex: 1 1 180px;
    min-width: 0;
  }

  .limit {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }

  .new-rule {
    padding-top: 1rem;
    border-top: 1px solid var(--border-color);
  }
</style>
