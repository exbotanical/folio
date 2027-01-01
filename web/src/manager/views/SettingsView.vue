<script setup lang="ts">
import { TabsContent, TabsList, TabsRoot, TabsTrigger } from 'reka-ui'

import { messageOf } from '../../api/client'
import { fieldLabel, valueLabel } from '../../lib/fields/values'
import { useFieldSettings, useFormSettings, useGenreSettings } from '../queries/settings'

import type { AppliesTo } from '../../api/generated/types.gen'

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

function list(values: null | readonly string[] | undefined): string {
  return values && values.length > 0 ? values.join('; ') : '–'
}
</script>

<template>
  <h1 tabindex="-1">Settings</h1>
  <p class="muted">
    The configuration file sets these values; the server reads it at start.
  </p>
  <TabsRoot default-value="fields">
    <TabsList class="tabs" aria-label="Settings">
      <TabsTrigger class="tab" value="fields">Fields</TabsTrigger>
      <TabsTrigger class="tab" value="genres">Subjects</TabsTrigger>
      <TabsTrigger class="tab" value="forms">Forms</TabsTrigger>
    </TabsList>

    <TabsContent value="fields">
      <h2>User fields</h2>
      <p v-if="fields.error.value" class="error" role="alert">
        {{ messageOf(fields.error.value) }}
      </p>
      <table v-else-if="fields.data.value" data-test="fields">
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
    </TabsContent>

    <TabsContent value="genres">
      <h2>Subject tree</h2>
      <p v-if="genres.error.value" class="error" role="alert">
        {{ messageOf(genres.error.value) }}
      </p>
      <table v-else-if="genres.data.value" data-test="genres">
        <thead>
          <tr>
            <th scope="col">Subject</th>
            <th scope="col">Key</th>
            <th scope="col">LCC ranges</th>
            <th scope="col">LCSH headings</th>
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
            <td>{{ list(subject.lcc) }}</td>
            <td>{{ list(subject.lcsh) }}</td>
          </tr>
        </tbody>
      </table>
    </TabsContent>

    <TabsContent value="forms">
      <h2>Form vocabulary</h2>
      <p v-if="forms.error.value" class="error" role="alert">
        {{ messageOf(forms.error.value) }}
      </p>
      <template v-else-if="forms.data.value">
        <p>
          A monograph that no mapping matches has the form
          <code>{{ forms.data.value.monograph_fallback }}</code>.
        </p>
        <table data-test="forms">
          <thead>
            <tr>
              <th scope="col">Form</th>
              <th scope="col">Key</th>
              <th scope="col">LCGFT terms</th>
              <th scope="col">LCSH subdivisions</th>
              <th scope="col">Wikidata genres</th>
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
            </tr>
          </tbody>
        </table>
      </template>
    </TabsContent>
  </TabsRoot>
</template>
