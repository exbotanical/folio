<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'

import { messageOf } from '../../api/client'
import { NOTHING } from '../../lib/library/selection'
import {
  pageCount,
  parseShelf,
  shelfQuery,
  SORTS,
  worksQuery,
} from '../../lib/library/shelf'
import AxisTree from '../components/library/AxisTree.vue'
import BulkPanel from '../components/library/BulkPanel.vue'
import FilterBar from '../components/library/FilterBar.vue'
import ShelfTable from '../components/library/ShelfTable.vue'
import { useLibraryTree, useLibraryWorks, useLocations } from '../queries/library'
import { useFieldSettings, useFormSettings, useGenreSettings } from '../queries/settings'

import type { Axis, Sort } from '../../api/generated/types.gen'
import type { Selection } from '../../lib/library/selection'
import type { Filters, ShelfState } from '../../lib/library/shelf'

const route = useRoute()
const router = useRouter()
const state = computed(() => parseShelf(route.query))
const works = useLibraryWorks(() => state.value)
const tree = useLibraryTree(
  () => state.value.axis,
  () => state.value.filters,
)
const fieldSettings = useFieldSettings()
const genreSettings = useGenreSettings()
const formSettings = useFormSettings()
const locations = useLocations()

const selection = ref<Selection>(NOTHING)
const search = ref(state.value.filters.q ?? '')

const rows = computed(() => works.data.value?.entries ?? [])
const total = computed(() => works.data.value?.total ?? 0)
const pages = computed(() => pageCount(total.value))
const forms = computed(() => formSettings.data.value?.vocabulary ?? [])
const formLabels = computed(
  () => new Map(forms.value.map(entry => [entry.key, entry.label])),
)
const subjects = computed(() => genreSettings.data.value?.subjects ?? [])

watch(
  () => state.value.filters.q,
  (q = '') => {
    search.value = q
  },
)

// A selection belongs to the rows it was made on.
watch(
  () => JSON.stringify(worksQuery(state.value)),
  () => {
    selection.value = NOTHING
  },
)

async function go(change: Partial<ShelfState>): Promise<void> {
  await router.push({ query: shelfQuery({ ...state.value, page: 1, ...change }) })
}

async function setAxis(axis: Axis): Promise<void> {
  await go({ axis, node: null })
}

async function setFilters(filters: Filters): Promise<void> {
  await go({ filters })
}

async function submitSearch(): Promise<void> {
  const q = search.value.trim()
  await go({ filters: { ...state.value.filters, q: q === '' ? undefined : q } })
}

async function sortBy(sort: Sort): Promise<void> {
  const reverse = sort === state.value.sort && state.value.order === 'asc'
  await go({ sort, order: reverse ? 'desc' : 'asc' })
}

async function setSort(event: Event): Promise<void> {
  const value = event.target instanceof HTMLSelectElement ? event.target.value : ''
  const match = SORTS.find(option => option.value === value)
  if (match) {
    await go({ sort: match.value })
  }
}

async function setOrder(event: Event): Promise<void> {
  const value = event.target instanceof HTMLSelectElement ? event.target.value : ''
  await go({ order: value === 'desc' ? 'desc' : 'asc' })
}

async function turn(page: number): Promise<void> {
  await router.push({ query: shelfQuery({ ...state.value, page }) })
}
</script>

<template>
  <h1 tabindex="-1">Library</h1>
  <form class="search" role="search" @submit.prevent="submitSearch">
    <label for="library-search">Search titles and names</label>
    <input id="library-search" v-model="search" type="search" autocomplete="off" />
    <button type="submit">Search</button>
  </form>
  <FilterBar
    :filters="state.filters"
    :subjects="subjects"
    :forms="forms"
    :locations="locations.data.value ?? []"
    :field-entries="fieldSettings.data.value ?? []"
    @update="setFilters"
  />
  <div class="shelf-layout">
    <AxisTree
      :axis="state.axis"
      :node="state.node"
      :tree="tree.data.value"
      @update:axis="setAxis"
      @select="node => go({ node })"
    />
    <div class="rows">
      <div class="actions toolbar">
        <p role="status" class="count" data-test="total">
          {{ total === 1 ? '1 work' : `${String(total)} works` }}
        </p>
        <div class="field">
          <label for="library-sort">Sort by</label>
          <select id="library-sort" :value="state.sort" @change="setSort">
            <option v-for="option in SORTS" :key="option.value" :value="option.value">
              {{ option.label }}
            </option>
          </select>
        </div>
        <div class="field">
          <label for="library-order">Order</label>
          <select id="library-order" :value="state.order" @change="setOrder">
            <option value="asc">Ascending</option>
            <option value="desc">Descending</option>
          </select>
        </div>
      </div>
      <p v-if="works.error.value" class="error" role="alert">
        The works did not load: {{ messageOf(works.error.value) }}
      </p>
      <p v-else-if="works.isLoading.value && !works.data.value">Loading the works…</p>
      <p v-else-if="rows.length === 0" class="muted">No works match.</p>
      <template v-else>
        <div class="table-scroll">
          <ShelfTable
            :rows="rows"
            :sort="state.sort"
            :order="state.order"
            :selection="selection"
            :form-labels="formLabels"
            @sort="sortBy"
            @select="chosen => (selection = chosen)"
          />
        </div>
        <nav v-if="pages > 1" class="actions pager" aria-label="Pages">
          <button type="button" :disabled="state.page <= 1" @click="turn(state.page - 1)">
            Previous page
          </button>
          <p>Page {{ state.page }} of {{ pages }}</p>
          <button
            type="button"
            :disabled="state.page >= pages"
            @click="turn(state.page + 1)"
          >
            Next page
          </button>
        </nav>
      </template>
      <BulkPanel
        v-if="selection.ids.length > 0"
        :works="selection.ids"
        :field-entries="fieldSettings.data.value ?? []"
        :subjects="subjects"
        :forms="forms"
        :locations="locations.data.value ?? []"
      />
    </div>
  </div>
</template>

<style scoped>
.search {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  align-items: center;
  margin-bottom: 1rem;
}

.search input {
  flex: 1;
  min-width: 12rem;
}

.shelf-layout {
  display: grid;
  grid-template-columns: minmax(12rem, 16rem) minmax(0, 1fr);
  gap: 1.5rem;
  align-items: start;
}

@media (max-width: 48rem) {
  .shelf-layout {
    grid-template-columns: 1fr;
  }
}

.rows {
  min-width: 0;
}

.toolbar {
  justify-content: space-between;
}

.toolbar .field {
  margin: 0;
}

.count {
  margin: 0;
}

.pager {
  justify-content: center;
  margin: 1rem 0;
}

.pager p {
  margin: 0;
}
</style>
