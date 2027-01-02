<script setup lang="ts">
import { TabsContent, TabsList, TabsRoot, TabsTrigger } from 'reka-ui'
import { inject } from 'vue'

import { messageOf } from '../../api/client'
import { fieldLabel, valueLabel } from '../../lib/fields/values'
import { APPEARANCE, MODES } from '../../lib/theme/appearance'
import { useFieldSettings, useFormSettings, useGenreSettings } from '../queries/settings'

import type { AppliesTo, FormEntry } from '../../api/generated/types.gen'

const appearance = inject(APPEARANCE)
const fields = useFieldSettings()
const genres = useGenreSettings()
const forms = useFormSettings()

const APPLIES_TO: Readonly<Record<AppliesTo, string>> = {
  work: 'Work',
  edition: 'Edition',
  item: 'Every item',
  physical: 'Physical copies',
}

function depth(key: string): number {
  return key.split('/').length - 1
}

function setMode(event: Event): void {
  const value = event.target instanceof HTMLInputElement ? event.target.value : ''
  const match = MODES.find(option => option.value === value)
  if (match) {
    void appearance?.setMode(match.value)
  }
}

function setTheme(event: Event): void {
  const value = event.target instanceof HTMLInputElement ? event.target.value : ''
  if (value !== '') {
    void appearance?.setTheme(value)
  }
}

/** The checks that an edition passes for a Wikidata genre to give its form. */
function wikidataChecks(form: FormEntry): string {
  if (!form.wikidata || form.wikidata.length === 0) {
    return '–'
  }
  const checks = [
    form.wikidata_lcc && form.wikidata_lcc.length > 0
      ? `LCC ${form.wikidata_lcc.join(', ')} or none`
      : null,
    form.wikidata_max_pages == null
      ? null
      : `at most ${String(form.wikidata_max_pages)} pages`,
    form.wikidata_min_pages == null
      ? null
      : `at least ${String(form.wikidata_min_pages)} pages`,
  ].filter(check => check !== null)
  return checks.length === 0 ? 'Always' : checks.join('; ')
}

function list(values: null | readonly string[] | undefined): string {
  return values && values.length > 0 ? values.join('; ') : '–'
}
</script>

<template>
  <h1 tabindex="-1">Settings</h1>
  <p class="muted">
    The server keeps the appearance for every browser. The configuration file sets the
    fields, subjects, and forms, and the server reads it at start.
  </p>
  <TabsRoot default-value="appearance">
    <TabsList class="tabs" aria-label="Settings">
      <TabsTrigger class="tab" value="appearance">Appearance</TabsTrigger>
      <TabsTrigger class="tab" value="fields">Fields</TabsTrigger>
      <TabsTrigger class="tab" value="genres">Subjects</TabsTrigger>
      <TabsTrigger class="tab" value="forms">Forms</TabsTrigger>
    </TabsList>

    <TabsContent value="appearance">
      <h2>Appearance</h2>
      <p v-if="appearance?.error" class="error" role="alert">
        {{ messageOf(appearance.error) }}
      </p>
      <div v-if="appearance?.view" class="choices">
        <fieldset>
          <legend>Light or dark</legend>
          <label v-for="option in MODES" :key="option.value" class="choice">
            <input
              type="radio"
              name="appearance"
              :value="option.value"
              :checked="appearance.view.mode === option.value"
              @change="setMode"
            />
            {{ option.label }}
          </label>
        </fieldset>
        <fieldset>
          <legend>Theme</legend>
          <div
            v-for="theme in appearance.view.themes"
            :key="theme.id"
            class="theme"
            :data-test="`theme-${theme.id}`"
          >
            <label class="choice">
              <input
                type="radio"
                name="theme"
                :value="theme.id"
                :checked="appearance.view.theme === theme.id"
                :disabled="!theme.valid"
                :aria-describedby="
                  theme.valid && theme.warnings.length === 0
                    ? undefined
                    : `theme-${theme.id}-notes`
                "
                @change="setTheme"
              />
              {{ theme.name }}
              <span class="count-text">{{ theme.appearances.join(' and ') }}</span>
            </label>
            <ul
              v-if="!theme.valid || theme.warnings.length > 0"
              :id="`theme-${theme.id}-notes`"
              class="theme-notes"
            >
              <li v-if="!theme.valid" class="error">Invalid: {{ theme.error }}</li>
              <li v-for="warning in theme.warnings" :key="warning" class="muted">
                {{ warning }}
              </li>
            </ul>
          </div>
        </fieldset>
      </div>
    </TabsContent>

    <TabsContent value="fields">
      <h2>User fields</h2>
      <p v-if="fields.error.value" class="error" role="alert">
        {{ messageOf(fields.error.value) }}
      </p>
      <div v-else-if="fields.data.value" class="table-scroll">
        <table data-test="fields">
          <thead>
            <tr>
              <th scope="col">Name</th>
              <th scope="col">Label</th>
              <th scope="col">Applies to</th>
              <th scope="col">Type</th>
              <th scope="col">Values</th>
              <th scope="col">Enabled</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="entry in fields.data.value" :key="entry.name">
              <td>
                <code>{{ entry.name }}</code>
              </td>
              <td>{{ fieldLabel(entry) }}</td>
              <td>{{ APPLIES_TO[entry.applies_to] }}</td>
              <td>{{ entry.type }}</td>
              <td>{{ list(entry.values?.map(valueLabel)) }}</td>
              <td>{{ entry.enabled === false ? 'No' : 'Yes' }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </TabsContent>

    <TabsContent value="genres">
      <h2>Subject tree</h2>
      <p v-if="genres.error.value" class="error" role="alert">
        {{ messageOf(genres.error.value) }}
      </p>
      <div v-else-if="genres.data.value" class="table-scroll">
        <table data-test="genres">
          <thead>
            <tr>
              <th scope="col">Subject</th>
              <th scope="col">Key</th>
              <th scope="col">LCSH headings</th>
              <th scope="col">Wikidata main subjects</th>
              <th scope="col">LCC ranges</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="subject in genres.data.value.subjects" :key="subject.key">
              <th
                scope="row"
                :style="{ paddingInlineStart: `${depth(subject.key) * 1.5}rem` }"
              >
                {{ subject.label }}
              </th>
              <td>
                <code>{{ subject.key }}</code>
              </td>
              <td>{{ list(subject.lcsh) }}</td>
              <td>{{ list(subject.wikidata) }}</td>
              <td>{{ list(subject.lcc) }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </TabsContent>

    <TabsContent value="forms">
      <h2>Form vocabulary</h2>
      <p v-if="forms.error.value" class="error" role="alert">
        {{ messageOf(forms.error.value) }}
      </p>
      <template v-else-if="forms.data.value">
        <p>
          A book that no classification supports has the form
          <code>{{ forms.data.value.monograph_fallback }}</code>, marked unverified.
        </p>
        <div class="table-scroll">
          <table data-test="forms">
            <thead>
              <tr>
                <th scope="col">Form</th>
                <th scope="col">Key</th>
                <th scope="col">LCGFT terms</th>
                <th scope="col">LCSH subdivisions</th>
                <th scope="col">Wikidata genres</th>
                <th scope="col">Wikidata genre accepted</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="form in forms.data.value.vocabulary" :key="form.key">
                <th scope="row">{{ form.label }}</th>
                <td>
                  <code>{{ form.key }}</code>
                </td>
                <td>{{ list(form.lcgft) }}</td>
                <td>{{ list(form.lcsh_subdivisions) }}</td>
                <td>{{ list(form.wikidata) }}</td>
                <td>{{ wikidataChecks(form) }}</td>
              </tr>
            </tbody>
          </table>
        </div>
      </template>
    </TabsContent>
  </TabsRoot>
</template>

<style scoped>
.choices {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(100%, 16rem), 1fr));
  gap: 0 16px;
}

.choice {
  display: flex;
  gap: 8px;
  align-items: center;
  min-height: 28px;
  color: var(--text);
}

.theme-notes {
  margin: 0 0 6px 24px;
  padding: 0;
  list-style: none;
  font-size: 12.5px;
}
</style>
