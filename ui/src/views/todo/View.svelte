<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import { get_todos, save_todos, type Todo } from '../../app/api';
  import { focus, focusMinutes, focusStats, secsLeft, startFocus, stopFocus } from '../../app/focus';
  import { byDue, errorText, formatCountdown, isoToLocalInput, localInputToIso } from '../../app/logic';
  import { formatDateISO, formatDuration } from '../daily/utils';

  /** null until the list is loaded. Nothing is saved before that, so a failed load cannot wipe it. */
  let todos: Todo[] | null = null;
  let loadError = '';
  let error = '';
  let deleted: Todo | null = null;

  let newTitle = '';
  let newDue = '';

  let editId = '';
  let editTitle = '';
  let editDue = '';

  let now = Date.now();
  const clock = setInterval(() => (now = Date.now()), 10_000);
  onDestroy(() => clearInterval(clock));

  onMount(load);

  async function load() {
    loadError = '';
    try {
      todos = await get_todos();
    } catch (err) {
      todos = null;
      loadError = errorText(err);
    }
  }

  async function save(next: Todo[]): Promise<boolean> {
    if (!todos) return false;
    todos = next;
    error = '';
    deleted = null;
    try {
      await save_todos(next);
      return true;
    } catch (err) {
      // Show what is really stored, not the change that got lost.
      await load();
      error = `Your last change was not saved: ${errorText(err)}`;
      return false;
    }
  }

  async function add() {
    if (!todos || !newTitle.trim()) return;
    const task: Todo = {
      id: crypto.randomUUID(),
      title: newTitle.trim(),
      due: localInputToIso(newDue),
      done_at: null,
      created: new Date().toISOString()
    };
    if (await save([...todos, task])) {
      newTitle = '';
      newDue = '';
    }
  }

  function change(id: string, fields: Partial<Todo>) {
    if (todos) save(todos.map((t) => (t.id === id ? { ...t, ...fields } : t)));
  }

  async function remove(task: Todo) {
    if (todos && (await save(todos.filter((t) => t.id !== task.id)))) deleted = task;
  }

  function undoDelete() {
    if (todos && deleted) save([...todos, deleted]);
  }

  function startEdit(task: Todo) {
    editId = task.id;
    editTitle = task.title;
    editDue = isoToLocalInput(task.due);
  }

  function saveEdit() {
    if (!editTitle.trim()) return;
    change(editId, { title: editTitle.trim(), due: localInputToIso(editDue) });
    editId = '';
  }

  function reschedule(due: Date | null) {
    editDue = isoToLocalInput(due && due.toISOString());
    saveEdit();
  }

  function nineOClockIn(days: number): Date {
    const d = new Date();
    d.setDate(d.getDate() + days);
    d.setHours(9, 0, 0, 0);
    return d;
  }

  async function run(action: Promise<void>) {
    error = '';
    try {
      await action;
    } catch (err) {
      error = errorText(err);
    }
  }

  function formatDue(iso: string): string {
    const d = new Date(iso);
    const day =
      formatDateISO(d) === formatDateISO(new Date())
        ? 'today'
        : d.toLocaleDateString(undefined, { weekday: 'short', day: 'numeric', month: 'short' });
    return `${day}, ${d.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' })}`;
  }

  const focusInput = (el: HTMLElement) => el.focus();

  $: open = (todos ?? []).filter((t) => !t.done_at).sort(byDue);
  $: done = (todos ?? [])
    .filter((t) => t.done_at)
    .sort((a, b) => Date.parse(b.done_at ?? '') - Date.parse(a.done_at ?? ''));
  $: byTask = $focusStats.stats?.by_task ?? {};
  $: runningId = $secsLeft > 0 ? $focus?.task_id : null;
</script>

<div class="page">
  <header>
    <h1 class="view-title">To-do</h1>
    <p class="view-subtitle">Plan your tasks. Focus on one to log the real time you spend on it.</p>
  </header>

  {#if error}
    <div class="banner error" role="alert">{error}</div>
  {/if}
  {#if $focusStats.error}
    <div class="banner error" role="alert">Focused time could not be loaded: {$focusStats.error}</div>
  {/if}

  {#if loadError}
    <div class="banner error" role="alert">
      <span>Your tasks could not be loaded, so nothing can be changed right now: {loadError}</span>
      <button type="button" class="btn small" on:click={load}>Try again</button>
    </div>
  {:else if !todos}
    <p class="field-hint">Loading tasks...</p>
  {:else}
    <form class="card-section field-row add" on:submit|preventDefault={add}>
      <label class="field-group grow">
        <span class="field-label">New task</span>
        <input class="text-input" type="text" required bind:value={newTitle} />
      </label>
      <label class="field-group">
        <span class="field-label">Due (optional)</span>
        <input class="text-input" type="datetime-local" bind:value={newDue} />
      </label>
      <button type="submit" class="btn primary">Add task</button>
    </form>

    {#if deleted}
      <div class="banner" role="status">
        <span>Deleted "{deleted.title}".</span>
        <button type="button" class="btn small" on:click={undoDelete}>Undo</button>
      </div>
    {/if}

    {#if open.length === 0}
      <p class="field-hint">No open tasks.</p>
    {/if}

    <ul class="tasks">
      {#each open as task (task.id)}
        {@const overdue = !!task.due && Date.parse(task.due) <= now}
        <li class="card-section task" class:overdue>
          {#if editId === task.id}
            <form class="edit" on:submit|preventDefault={saveEdit}>
              <div class="field-row">
                <label class="field-group grow">
                  <span class="field-label">Task</span>
                  <input class="text-input" type="text" required bind:value={editTitle} use:focusInput />
                </label>
                <label class="field-group">
                  <span class="field-label">Due (optional)</span>
                  <input class="text-input" type="datetime-local" bind:value={editDue} />
                </label>
              </div>
              <div class="field-row reschedule">
                <span class="field-label">Reschedule to</span>
                <div class="preset-chips">
                  <button type="button" class="chip-btn" on:click={() => reschedule(new Date(Date.now() + 3_600_000))}>
                    In 1 hour
                  </button>
                  <button type="button" class="chip-btn" on:click={() => reschedule(nineOClockIn(1))}>Tomorrow 09:00</button>
                  <button type="button" class="chip-btn" on:click={() => reschedule(nineOClockIn(7))}>In a week, 09:00</button>
                  <button type="button" class="chip-btn" on:click={() => reschedule(null)}>No due date</button>
                </div>
              </div>
              <div class="field-row">
                <button type="submit" class="btn small primary">Save</button>
                <button type="button" class="btn small" on:click={() => (editId = '')}>Cancel</button>
              </div>
            </form>
          {:else}
            <div class="text">
              <label class="check">
                <input
                  type="checkbox"
                  checked={false}
                  on:change={() => change(task.id, { done_at: new Date().toISOString() })}
                />
                <span>{task.title}</span>
              </label>
              <p class="meta field-hint">
                {#if task.due}
                  <span class:late={overdue}>{overdue ? 'Overdue since' : 'Due'} {formatDue(task.due)}</span>
                {/if}
                {#if byTask[task.id]}
                  <span>{formatDuration(byTask[task.id])} focused</span>
                {/if}
              </p>
            </div>
            <div class="actions">
              {#if runningId === task.id}
                <button type="button" class="btn small primary" on:click={() => run(stopFocus())}>
                  Stop ({formatCountdown($secsLeft)})
                </button>
              {:else}
                <button
                  type="button"
                  class="btn small"
                  title={$secsLeft > 0
                    ? `Replace the running session with ${$focusMinutes} minutes on this task`
                    : `Start a ${$focusMinutes} minute focus session on this task`}
                  on:click={() => run(startFocus($focusMinutes, task))}
                >
                  Focus {$focusMinutes} min
                </button>
              {/if}
              <button type="button" class="btn small" on:click={() => startEdit(task)}>Edit</button>
              <button type="button" class="btn small" on:click={() => remove(task)}>Delete</button>
            </div>
          {/if}
        </li>
      {/each}
    </ul>

    {#if done.length > 0}
      <details>
        <summary>Done ({done.length})</summary>
        <ul class="tasks">
          {#each done as task (task.id)}
            <li class="card-section secondary task">
              <div class="text">
                <label class="check">
                  <input type="checkbox" checked on:change={() => change(task.id, { done_at: null })} />
                  <span class="done">{task.title}</span>
                </label>
                <p class="meta field-hint">
                  <span>Done {formatDue(task.done_at ?? '')}</span>
                  {#if byTask[task.id]}
                    <span>{formatDuration(byTask[task.id])} focused</span>
                  {/if}
                </p>
              </div>
              <button type="button" class="btn small" on:click={() => remove(task)}>Delete</button>
            </li>
          {/each}
        </ul>
      </details>
    {/if}
  {/if}
</div>

<style>
  .add,
  .task {
    flex-direction: row;
  }

  .tasks {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
  }

  .task {
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.75rem 1rem;
  }

  .task.overdue {
    box-shadow: inset 3px 0 0 var(--danger-text);
  }

  .text {
    flex: 1 1 240px;
    min-width: 0;
  }

  .check {
    display: flex;
    align-items: flex-start;
    gap: 0.65rem;
    font-size: 0.95rem;
    cursor: pointer;
  }

  .check input {
    width: 16px;
    height: 16px;
    margin: 0.15rem 0 0 0;
    flex-shrink: 0;
  }

  .done {
    color: var(--text-secondary);
    text-decoration: line-through;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 0.15rem 1rem;
    margin: 0.2rem 0 0 calc(16px + 0.65rem);
  }

  .late {
    color: var(--danger-text);
    font-weight: 600;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
    font-variant-numeric: tabular-nums;
  }

  .edit {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 0.85rem;
  }

  .reschedule {
    align-items: center;
  }

  summary {
    padding: 0.35rem 0;
    margin-bottom: 0.35rem;
    font-size: 0.88rem;
    font-weight: 600;
    color: var(--text-secondary);
    cursor: pointer;
  }
</style>
