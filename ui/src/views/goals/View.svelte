<script lang="ts">
  import { onMount, tick } from 'svelte';
  import {
    get_category_times,
    get_settings,
    update_settings,
    type Category,
    type CategoryTime
  } from '../../app/api';
  import { errorText, goalStatus, toLines, trackingDate } from '../../app/logic';
  import { formatDuration, shiftDate } from '../daily/utils';

  /** A category as the form edits it. */
  interface Row {
    id: number;
    name: string;
    patterns: string;
    goal: 'none' | Category['goal_kind'];
    mins: number | null;
  }

  let dayStart = '00:00';
  let categories: Category[] = [];
  let today: CategoryTime[] = [];
  let week: CategoryTime[] = [];
  let weekBefore: CategoryTime[] = [];
  let timesError = '';

  /** null until the settings are loaded, so a failed load cannot wipe the categories. */
  let rows: Row[] | null = null;
  let nextId = 0;
  let form: HTMLFormElement;
  let editorError = '';
  let saved = false;
  let removed: { row: Row; index: number } | null = null;

  onMount(load);

  async function load() {
    editorError = '';
    try {
      const settings = await get_settings();
      dayStart = settings.day_start;
      categories = settings.categories;
      rows = categories.map((c) => ({
        id: nextId++,
        name: c.name,
        patterns: c.patterns.join('\n'),
        goal: c.goal_mins === null ? 'none' : c.goal_kind,
        mins: c.goal_mins
      }));
    } catch (err) {
      editorError = `The categories could not be loaded: ${errorText(err)}`;
    }
    await loadTimes();
  }

  async function loadTimes() {
    const date = trackingDate(new Date(), dayStart);
    timesError = '';
    try {
      [today, week, weekBefore] = await Promise.all([
        get_category_times(date, date),
        get_category_times(shiftDate(date, -6), date),
        get_category_times(shiftDate(date, -13), shiftDate(date, -7))
      ]);
    } catch (err) {
      timesError = `Your times could not be loaded: ${errorText(err)}`;
    }
  }

  async function save() {
    saved = false;
    if (!rows || !form.reportValidity()) return;
    const names = rows.map((r) => r.name.trim().toLowerCase());
    if (names.includes('other')) {
      editorError = 'Not saved: "Other" is already used for everything that matches no category.';
      return;
    }
    if (new Set(names).size < names.length) {
      editorError = 'Not saved: two categories have the same name.';
      return;
    }
    editorError = '';
    try {
      const settings = await update_settings({
        categories: rows.map((r) => ({
          name: r.name.trim(),
          patterns: toLines(r.patterns),
          goal_mins: r.goal === 'none' ? null : r.mins,
          goal_kind: r.goal === 'none' ? 'at_least' : r.goal
        }))
      });
      categories = settings.categories;
      saved = true;
    } catch (err) {
      editorError = `The categories were not saved: ${errorText(err)}`;
      return;
    }
    await loadTimes();
  }

  /** Shows the new rows first, because saving checks the form on the page. */
  async function setRows(next: Row[]) {
    rows = next;
    removed = null;
    await tick();
    save();
  }

  async function add() {
    const row: Row = { id: nextId++, name: '', patterns: '', goal: 'none', mins: null };
    rows = [...(rows ?? []), row];
    saved = false;
    await tick();
    document.getElementById(`name-${row.id}`)?.focus();
  }

  async function move(index: number, by: -1 | 1) {
    if (!rows) return;
    const next = [...rows];
    const [row] = next.splice(index, 1);
    next.splice(index + by, 0, row);
    await setRows(next);
    // Moving the row drops the keyboard focus. The button is off at either end of the list.
    const [same, other] = by < 0 ? ['up', 'down'] : ['down', 'up'];
    const button = document.getElementById(`${same}-${row.id}`) as HTMLButtonElement | null;
    (button?.disabled ? document.getElementById(`${other}-${row.id}`) : button)?.focus();
  }

  async function remove(index: number) {
    if (!rows) return;
    const row = rows[index];
    await setRows(rows.filter((r) => r !== row));
    if (row.name.trim()) removed = { row, index };
  }

  function undoRemove() {
    if (!rows || !removed) return;
    const next = [...rows];
    next.splice(removed.index, 0, removed.row);
    setRows(next);
  }

  function describe(secs: number, category: Category) {
    const goalMins = category.goal_mins ?? 0;
    const status = goalStatus(secs, goalMins, category.goal_kind);
    const time = formatDuration(status.secs);
    const text = {
      to_go: `${time} to go`,
      reached: '✓ Goal reached',
      left: `${time} left`,
      over: `⚠ ${time} over the limit`
    }[status.state];
    return {
      text,
      over: status.state === 'over',
      percent: goalMins > 0 ? Math.min(100, (secs / 60 / goalMins) * 100) : secs > 0 ? 100 : 0
    };
  }

  function compare(now: number, before: number): string {
    // Below a minute both columns look the same.
    if (Math.abs(now - before) < 60) return 'Same';
    return `${formatDuration(Math.abs(now - before))} ${now > before ? 'more' : 'less'}`;
  }

  const secsOf = (times: CategoryTime[], name: string) => times.find((t) => t.name === name)?.secs ?? 0;
</script>

<div class="page">
  <header>
    <h1 class="view-title">Goals</h1>
    <p class="view-subtitle">See where your time goes and how it compares with what you want.</p>
  </header>

  {#if timesError}
    <div class="banner error" role="alert">
      <span>{timesError}</span>
      <button type="button" class="btn small" on:click={loadTimes}>Try again</button>
    </div>
  {:else}
    <section class="card-section">
      <h2 class="card-title">Today</h2>
      <ul class="plain">
        {#each today as { name, secs } (name)}
          {@const category = categories.find((c) => c.name === name)}
          <li>
            <div class="goal-line">
              <span class="name">{name}</span>
              <span>
                <strong>{formatDuration(secs)}</strong>
                {#if category && category.goal_mins !== null}
                  <span class="muted">
                    {category.goal_kind === 'at_least' ? 'Goal: at least' : 'Limit: at most'}
                    {formatDuration(category.goal_mins * 60)}
                  </span>
                {/if}
              </span>
            </div>
            {#if category && category.goal_mins !== null}
              {@const goal = describe(secs, category)}
              <div class="goal-line">
                <div class="track" aria-hidden="true">
                  <div
                    class="fill"
                    class:limit={category.goal_kind === 'at_most'}
                    class:over={goal.over}
                    style="width: {goal.percent}%"
                  ></div>
                </div>
                <span class="status" class:over={goal.over}>{goal.text}</span>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
    </section>

    <section class="card-section">
      <div>
        <h2 class="card-title">Last 7 days</h2>
        <p class="card-description">Today so far and the 6 days before it, compared with the 7 days before that.</p>
      </div>
      <table>
        <thead>
          <tr>
            <th scope="col">Category</th>
            <th scope="col">Last 7 days</th>
            <th scope="col">7 days before</th>
            <th scope="col">Change</th>
          </tr>
        </thead>
        <tbody>
          {#each week as { name, secs } (name)}
            {@const before = secsOf(weekBefore, name)}
            <tr>
              <th scope="row">{name}</th>
              <td>{formatDuration(secs)}</td>
              <td>{formatDuration(before)}</td>
              <td>{compare(secs, before)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </section>
  {/if}

  <section class="card-section">
    <div>
      <h2 class="card-title">Categories</h2>
      <p class="card-description">
        Time goes to the first category that matches the app name, the window title or the site, so the
        order matters. Everything else counts as "Other".
      </p>
    </div>

    {#if editorError}
      <div class="banner error" role="alert">
        <span>{editorError}</span>
        {#if !rows}
          <button type="button" class="btn small" on:click={load}>Try again</button>
        {/if}
      </div>
    {/if}

    {#if rows}
      <form bind:this={form} on:change={save} on:submit|preventDefault>
        <ol class="plain">
          {#each rows as row, i (row.id)}
            <li class="category">
              <div class="field-row">
                <label class="field-group grow">
                  <span class="field-label">Name</span>
                  <input
                    id="name-{row.id}"
                    class="text-input"
                    type="text"
                    required
                    pattern=".*\S.*"
                    title="A name for this category"
                    bind:value={row.name}
                  />
                </label>
                <label class="field-group">
                  <span class="field-label">Daily goal</span>
                  <select class="text-input" bind:value={row.goal} on:change={() => (row.mins ??= 60)}>
                    <option value="none">No goal</option>
                    <option value="at_least">At least</option>
                    <option value="at_most">At most</option>
                  </select>
                </label>
                {#if row.goal !== 'none'}
                  <label class="field-group">
                    <span class="field-label">Minutes</span>
                    <input
                      class="text-input minutes"
                      type="number"
                      required
                      min={row.goal === 'at_least' ? 1 : 0}
                      max="1440"
                      bind:value={row.mins}
                    />
                  </label>
                {/if}
              </div>
              <label class="field-group">
                <span class="field-label">Apps, title words and sites, one per line</span>
                <textarea class="text-input" rows="3" bind:value={row.patterns}></textarea>
              </label>
              <div class="field-row">
                <button
                  id="up-{row.id}"
                  type="button"
                  class="btn small"
                  disabled={i === 0}
                  aria-label="Move {row.name} up"
                  on:click={() => move(i, -1)}
                >
                  ↑ Up
                </button>
                <button
                  id="down-{row.id}"
                  type="button"
                  class="btn small"
                  disabled={i === rows.length - 1}
                  aria-label="Move {row.name} down"
                  on:click={() => move(i, 1)}
                >
                  ↓ Down
                </button>
                <button
                  type="button"
                  class="btn small"
                  aria-label="Remove {row.name}"
                  on:click={() => remove(i)}
                >
                  Remove
                </button>
              </div>
            </li>
          {/each}
        </ol>
      </form>

      {#if removed}
        <div class="banner" role="status">
          <span>Removed "{removed.row.name}".</span>
          <button type="button" class="btn small" on:click={undoRemove}>Undo</button>
        </div>
      {/if}

      <div class="field-row footer">
        <button type="button" class="btn" on:click={add}>Add category</button>
        <span class="field-hint" role="status">{saved ? 'Categories saved.' : ''}</span>
      </div>
    {/if}
  </section>
</div>

<style>
  .plain {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 1rem;
  }

  .goal-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.25rem 1rem;
    font-size: 0.9rem;
    font-variant-numeric: tabular-nums;
  }

  .name {
    font-weight: 600;
  }

  .muted {
    margin-left: 0.5rem;
    color: var(--text-secondary);
  }

  .track {
    flex: 1 1 180px;
    height: 8px;
    border-radius: var(--radius-sm);
    background-color: var(--accent-light);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    border-radius: var(--radius-sm);
    background-color: var(--accent);
  }

  /* Limits are striped, so they do not look like a goal that fills up */
  .fill.limit {
    background: repeating-linear-gradient(135deg, var(--accent) 0 4px, transparent 4px 7px);
  }

  .fill.over {
    background: repeating-linear-gradient(135deg, var(--danger-text) 0 4px, transparent 4px 7px);
  }

  .status {
    flex: 0 0 170px;
    margin-left: auto;
    text-align: right;
    font-size: 0.84rem;
    color: var(--text-secondary);
  }

  .status.over {
    color: var(--danger-text);
    font-weight: 600;
  }

  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 0.88rem;
    font-variant-numeric: tabular-nums;
  }

  th,
  td {
    padding: 0.5rem 0.5rem;
    border-bottom: 1px solid var(--border-color);
    text-align: right;
  }

  tbody tr:last-child > * {
    border-bottom: none;
  }

  th:first-child {
    padding-left: 0;
    text-align: left;
  }

  thead th {
    overflow-wrap: normal;
    font-weight: 500;
    color: var(--text-secondary);
  }

  .category {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding: 1rem;
    border: 1px solid var(--border-color);
    border-radius: var(--radius-md);
  }

  .minutes {
    width: 100px;
  }

  .footer {
    align-items: center;
  }
</style>
