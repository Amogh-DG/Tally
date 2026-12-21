<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import {
    get_settings,
    update_settings,
    export_json,
    type Settings
  } from '../../app/api';
  import { toLines, trackingDate } from '../../app/logic';

  let currentSettings: Settings | null = null;
  let loading = true;
  let saving = false;
  let errorMsg: string | null = null;
  let successMsg: string | null = null;
  let successTimer: any = null;

  // Form model
  let afkTimeoutSecs: number = 180;
  let dayStart: string = '00:00';
  let port: number = 5610;
  let dataDir: string = '%APPDATA%\\Tally\\data';
  let extensionOrigins: string[] = [];
  let privatePatterns = '';
  let breakReminderMins: number = 90;
  let recapTime = '21:00';

  // Validation errors
  let validationErrors: { afk?: string; dayStart?: string } = {};

  // JSON Export state
  let exportFrom = '';
  let exportTo = '';
  let exportPath = '';
  let exporting = false;
  let exportResultMsg: string | null = null;
  let exportErrorMsg: string | null = null;

  async function handleExport() {
    exporting = true;
    exportResultMsg = null;
    exportErrorMsg = null;
    try {
      const written = await export_json(exportFrom, exportTo, exportPath.trim());
      exportResultMsg = `Exported JSON to ${written}`;
    } catch (err: any) {
      exportErrorMsg = err?.message || String(err) || 'Export failed';
    } finally {
      exporting = false;
    }
  }

  onMount(() => {
    loadSettings();
  });

  onDestroy(() => clearTimeout(successTimer));

  async function loadSettings() {
    loading = true;
    errorMsg = null;
    try {
      const data = await get_settings();
      currentSettings = data;
      fillForm(data);
      exportFrom = exportTo = trackingDate(new Date(), dayStart);
      exportPath = `tally-export-${exportTo}.json`;
      port = data.port || 5610;
      dataDir = data.data_dir || '%APPDATA%\\Tally\\data';
      extensionOrigins = data.extension_origins || [];
    } catch (err: any) {
      errorMsg = err?.message || String(err) || 'Failed to load settings';
    } finally {
      loading = false;
    }
  }

  function fillForm(data: Settings) {
    afkTimeoutSecs = data.afk_timeout_secs;
    dayStart = data.day_start || '00:00';
    privatePatterns = data.private_patterns.join('\n');
    breakReminderMins = data.break_reminder_mins;
    recapTime = data.recap_time;
  }

  function validate(): boolean {
    const errors: { afk?: string; dayStart?: string } = {};

    if (!afkTimeoutSecs || afkTimeoutSecs < 5 || isNaN(afkTimeoutSecs)) {
      errors.afk = 'AFK timeout must be at least 5 seconds.';
    } else if (afkTimeoutSecs > 86400) {
      errors.afk = 'AFK timeout cannot exceed 24 hours (86,400 seconds).';
    }

    const timeRegex = /^([01]\d|2[0-3]):([0-5]\d)$/;
    if (!dayStart || !timeRegex.test(dayStart.trim())) {
      errors.dayStart = 'Start of day must be in HH:MM 24-hour format (e.g. 00:00 or 04:00).';
    }

    validationErrors = errors;
    return Object.keys(errors).length === 0;
  }

  async function handleSave() {
    if (!validate()) {
      return;
    }

    saving = true;
    errorMsg = null;
    successMsg = null;
    clearTimeout(successTimer);

    try {
      currentSettings = await update_settings({
        afk_timeout_secs: Math.round(Number(afkTimeoutSecs)),
        day_start: dayStart.trim(),
        private_patterns: toLines(privatePatterns),
        break_reminder_mins: breakReminderMins,
        recap_time: recapTime
      });
      fillForm(currentSettings);

      successMsg = 'Settings saved.';
      successTimer = setTimeout(() => {
        successMsg = null;
      }, 5000);
    } catch (err: any) {
      errorMsg = err?.message || String(err) || 'Failed to save settings';
    } finally {
      saving = false;
    }
  }

  function resetToDefaults() {
    // The private list stays: it is personal data, not a preference.
    afkTimeoutSecs = 180;
    dayStart = '00:00';
    breakReminderMins = 90;
    recapTime = '21:00';
    validationErrors = {};
  }

  function discardChanges() {
    if (currentSettings) {
      fillForm(currentSettings);
      validationErrors = {};
    }
  }

  $: hasChanges =
    currentSettings !== null &&
    (afkTimeoutSecs !== currentSettings.afk_timeout_secs ||
      dayStart !== currentSettings.day_start ||
      privatePatterns !== currentSettings.private_patterns.join('\n') ||
      breakReminderMins !== currentSettings.break_reminder_mins ||
      recapTime !== currentSettings.recap_time);
</script>

<div class="page">
  <header>
    <h1 class="view-title">Settings</h1>
    <p class="view-subtitle">Choose what Tally records, when a day starts and when it reminds you.</p>
  </header>

  <!-- Notification banners -->
  {#if successMsg}
    <div class="banner success" role="status" aria-live="polite">
      <div class="banner-content">
        <svg class="banner-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <path d="M22 11.08V12a10 10 0 1 1-5.93-9.14" />
          <polyline points="22 4 12 14.01 9 11.01" />
        </svg>
        <span>{successMsg}</span>
      </div>
      <button
        type="button"
        class="banner-close"
        on:click={() => (successMsg = null)}
        aria-label="Dismiss message"
      >
        ✕
      </button>
    </div>
  {/if}

  {#if errorMsg}
    <div class="banner error" role="alert">
      <div class="banner-content">
        <svg class="banner-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
          <circle cx="12" cy="12" r="10" />
          <line x1="12" y1="8" x2="12" y2="12" />
          <line x1="12" y1="16" x2="12.01" y2="16" />
        </svg>
        <span>{errorMsg}</span>
      </div>
      <button
        type="button"
        class="banner-close"
        on:click={() => (errorMsg = null)}
        aria-label="Dismiss error"
      >
        ✕
      </button>
    </div>
  {/if}

  {#if loading}
    <div class="loading-state">
      <div class="spinner"></div>
      <p>Loading settings...</p>
    </div>
  {:else if !currentSettings}
    <!-- Saving a form that never loaded would overwrite the real settings -->
    <div><button type="button" class="btn" on:click={loadSettings}>Try again</button></div>
  {:else}
    <form class="settings-form" on:submit|preventDefault={handleSave}>
      <!-- Section 1: AFK Timeout -->
      <section class="card-section">
        <div class="card-header">
          <div class="section-badge">1</div>
          <div class="header-text">
            <h2 class="card-title">AFK Timeout</h2>
            <p class="card-description">
              The duration of user inactivity before Tally marks the state as AFK. Window and website tracking are paused while AFK.
            </p>
          </div>
        </div>

        <div class="field-group">
          <label for="afk-timeout" class="field-label">
            Timeout in seconds
          </label>
          <div class="input-with-presets">
            <div class="input-unit-wrapper">
              <input
                id="afk-timeout"
                type="number"
                min="5"
                max="86400"
                step="1"
                class="text-input"
                class:has-error={!!validationErrors.afk}
                bind:value={afkTimeoutSecs}
                on:input={() => {
                  if (validationErrors.afk) validate();
                }}
              />
              <span class="unit-label">sec</span>
            </div>

            <!-- Quick Presets -->
            <div class="preset-chips">
              <button
                type="button"
                class="chip-btn"
                class:selected={afkTimeoutSecs === 60}
                on:click={() => {
                  afkTimeoutSecs = 60;
                  validate();
                }}
              >
                1 min (60s)
              </button>
              <button
                type="button"
                class="chip-btn"
                class:selected={afkTimeoutSecs === 180}
                on:click={() => {
                  afkTimeoutSecs = 180;
                  validate();
                }}
              >
                3 min (default)
              </button>
              <button
                type="button"
                class="chip-btn"
                class:selected={afkTimeoutSecs === 300}
                on:click={() => {
                  afkTimeoutSecs = 300;
                  validate();
                }}
              >
                5 min (300s)
              </button>
              <button
                type="button"
                class="chip-btn"
                class:selected={afkTimeoutSecs === 600}
                on:click={() => {
                  afkTimeoutSecs = 600;
                  validate();
                }}
              >
                10 min (600s)
              </button>
            </div>
          </div>

          {#if validationErrors.afk}
            <span class="field-error">{validationErrors.afk}</span>
          {:else}
            <span class="field-hint">
              Current setting: {Math.floor(afkTimeoutSecs / 60)} min {afkTimeoutSecs % 60} sec
            </span>
          {/if}
        </div>
      </section>

      <!-- Section 2: Start of Day -->
      <section class="card-section">
        <div class="card-header">
          <div class="section-badge">2</div>
          <div class="header-text">
            <h2 class="card-title">Start of Day</h2>
            <p class="card-description">
              The hour when a new tracking day begins. If you frequently work past midnight, set this to 04:00 to keep late-night work in the previous day's tally.
            </p>
          </div>
        </div>

        <div class="field-group">
          <label for="day-start" class="field-label">
            Day transition time (24-hour format HH:MM)
          </label>
          <div class="input-with-presets">
            <div class="input-unit-wrapper">
              <input
                id="day-start"
                type="text"
                placeholder="00:00"
                maxlength="5"
                class="text-input"
                class:has-error={!!validationErrors.dayStart}
                bind:value={dayStart}
                on:input={() => {
                  if (validationErrors.dayStart) validate();
                }}
              />
            </div>

            <!-- Quick Presets -->
            <div class="preset-chips">
              <button
                type="button"
                class="chip-btn"
                class:selected={dayStart === '00:00'}
                on:click={() => {
                  dayStart = '00:00';
                  validate();
                }}
              >
                00:00 (Midnight default)
              </button>
              <button
                type="button"
                class="chip-btn"
                class:selected={dayStart === '04:00'}
                on:click={() => {
                  dayStart = '04:00';
                  validate();
                }}
              >
                04:00 (Night owl)
              </button>
              <button
                type="button"
                class="chip-btn"
                class:selected={dayStart === '06:00'}
                on:click={() => {
                  dayStart = '06:00';
                  validate();
                }}
              >
                06:00 (Early morning)
              </button>
            </div>
          </div>

          {#if validationErrors.dayStart}
            <span class="field-error">{validationErrors.dayStart}</span>
          {:else}
            <span class="field-hint">
              Daily reports partition time based on this threshold.
            </span>
          {/if}
        </div>
      </section>

      <!-- Section 3: Private patterns -->
      <section class="card-section">
        <div class="card-header">
          <div class="section-badge">3</div>
          <div class="header-text">
            <h2 class="card-title">Private</h2>
            <p class="card-description">
              Windows and tabs that match an entry are never recorded. An entry matches the app name, the
              window title or the site, so a short word can match too much.
            </p>
          </div>
        </div>

        <label class="field-group">
          <span class="field-label">Apps, title words and sites, one per line</span>
          <textarea class="text-input" rows="4" placeholder="mybank.com" bind:value={privatePatterns}></textarea>
        </label>
      </section>

      <!-- Section 4: Reminders -->
      <section class="card-section">
        <div class="card-header">
          <div class="section-badge">4</div>
          <div class="header-text">
            <h2 class="card-title">Reminders</h2>
            <p class="card-description">
              Tally can tell you to take a break and show a short recap of your day.
            </p>
          </div>
        </div>

        <div class="info-grid">
          <label class="field-group">
            <span class="field-label">Break reminder after (minutes)</span>
            <input class="text-input" type="number" required min="0" max="1440" bind:value={breakReminderMins} />
            <span class="field-hint">Time without a break. 0 turns it off.</span>
          </label>
          <label class="field-group">
            <span class="field-label">Daily recap at</span>
            <input class="text-input" type="time" bind:value={recapTime} />
            <span class="field-hint">Leave it blank to turn it off.</span>
          </label>
        </div>
      </section>

      <!-- Section 5: Read-only Server & System Info -->
      <section class="card-section secondary">
        <div class="card-header">
          <div class="header-text">
            <h2 class="card-title muted">System Information</h2>
            <p class="card-description">
              Internal storage and connection details configured in settings.json.
            </p>
          </div>
        </div>

        <div class="info-grid">
          <div class="info-cell">
            <span class="cell-label">Server Port</span>
            <span class="cell-value">{port}</span>
          </div>
          <div class="info-cell">
            <span class="cell-label">Data Directory</span>
            <span class="cell-value path" title={dataDir}>{dataDir}</span>
          </div>
          <div class="info-cell">
            <span class="cell-label">Extension Origins</span>
            <span class="cell-value">
              {extensionOrigins.length > 0 ? extensionOrigins.join(', ') : 'None configured'}
            </span>
          </div>
        </div>
      </section>

      <!-- Section 6: Data Export -->
      <section class="card-section">
        <div class="card-header">
          <div class="section-badge">5</div>
          <div class="header-text">
            <h2 class="card-title">Export JSON</h2>
            <p class="card-description">
              Export recorded events and computed analytics for a date range to a JSON file.
            </p>
          </div>
        </div>

        <div class="info-grid">
          <div class="field-group">
            <label for="export-from" class="field-label">From</label>
            <input id="export-from" type="date" class="text-input" bind:value={exportFrom} />
          </div>
          <div class="field-group">
            <label for="export-to" class="field-label">To</label>
            <input id="export-to" type="date" class="text-input" bind:value={exportTo} />
          </div>
          <div class="field-group">
            <label for="export-path" class="field-label">Output File Path</label>
            <input
              id="export-path"
              type="text"
              class="text-input"
              bind:value={exportPath}
            />
          </div>
        </div>

        {#if exportResultMsg}
          <div class="banner success" role="status">{exportResultMsg}</div>
        {/if}
        {#if exportErrorMsg}
          <div class="banner error" role="alert">{exportErrorMsg}</div>
        {/if}

        <div>
          <button
            type="button"
            class="btn"
            on:click={handleExport}
            disabled={exporting || !exportPath.trim()}
          >
            {exporting ? 'Exporting...' : 'Export JSON'}
          </button>
        </div>
      </section>

      <!-- Action Footer -->
      <footer class="form-actions">
        <div class="left-actions">
          <button
            type="button"
            class="btn"
            on:click={resetToDefaults}
            disabled={saving}
          >
            Reset to defaults
          </button>
          {#if hasChanges}
            <button
              type="button"
              class="btn"
              on:click={discardChanges}
              disabled={saving}
            >
              Discard changes
            </button>
          {/if}
        </div>

        <button
          type="submit"
          class="btn primary"
          disabled={saving}
        >
          {#if saving}
            <span class="button-spinner"></span>
            <span>Saving...</span>
          {:else}
            <svg class="btn-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
              <path d="M19 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11l5 5v11a2 2 0 0 1-2 2z" />
              <polyline points="17 21 17 13 7 13 7 21" />
              <polyline points="7 3 7 8 15 8" />
            </svg>
            <span>Save Settings</span>
          {/if}
        </button>
      </footer>
    </form>
  {/if}
</div>

<style>
  .banner-content {
    display: flex;
    align-items: center;
    gap: 0.65rem;
  }

  .banner-icon {
    width: 18px;
    height: 18px;
    flex-shrink: 0;
  }

  .banner-close {
    background: transparent;
    border: none;
    font-size: 0.9rem;
    cursor: pointer;
    color: inherit;
    padding: 0.2rem 0.4rem;
    border-radius: var(--radius-sm);
  }

  .settings-form {
    display: flex;
    flex-direction: column;
    gap: 1.25rem;
  }

  .card-header {
    display: flex;
    align-items: flex-start;
    gap: 0.85rem;
  }

  .section-badge {
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background-color: var(--accent-light);
    color: var(--accent);
    font-weight: 700;
    font-size: 0.8rem;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    margin-top: 0.1rem;
  }

  .header-text {
    flex: 1;
  }

  .card-title.muted {
    font-size: 0.95rem;
    color: var(--text-secondary);
  }

  .input-with-presets {
    display: flex;
    align-items: center;
    gap: 1rem;
    flex-wrap: wrap;
  }

  .input-unit-wrapper {
    position: relative;
    display: flex;
    align-items: center;
  }

  .input-unit-wrapper .text-input {
    width: 140px;
    padding-right: 2rem;
  }

  .info-grid .text-input {
    width: 100%;
  }

  .unit-label {
    position: absolute;
    right: 0.65rem;
    font-size: 0.8rem;
    color: var(--text-muted);
    pointer-events: none;
  }

  /* Info Grid */
  .info-grid {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 0.75rem;
  }

  .info-cell {
    background-color: var(--bg-card);
    border: 1px solid var(--border-color);
    border-radius: var(--radius-md);
    padding: 0.65rem 0.85rem;
    display: flex;
    flex-direction: column;
    gap: 0.2rem;
  }

  .cell-label {
    font-size: 0.72rem;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-muted);
    font-weight: 600;
  }

  .cell-value {
    font-size: 0.86rem;
    font-weight: 500;
    color: var(--text-primary);
  }

  .cell-value.path {
    font-family: monospace;
    font-size: 0.8rem;
    word-break: break-all;
  }

  /* Actions */
  .form-actions {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 1rem;
    padding-top: 0.5rem;
  }

  .left-actions {
    display: flex;
    gap: 0.5rem;
  }

  .btn-icon {
    width: 16px;
    height: 16px;
  }

  .button-spinner {
    width: 14px;
    height: 14px;
    border: 2px solid rgba(255, 255, 255, 0.4);
    border-top-color: #ffffff;
    border-radius: 50%;
    animation: spin 0.7s linear infinite;
  }

  .loading-state {
    padding: 3rem 1rem;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 0.75rem;
    color: var(--text-muted);
  }

  .spinner {
    width: 24px;
    height: 24px;
    border: 2.5px solid var(--border-color);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.7s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
