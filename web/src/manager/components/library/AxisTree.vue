<script setup lang="ts">
import { computed, nextTick, ref, useTemplateRef, watch } from 'vue'

import { AXES, UNSORTED } from '../../../lib/library/shelf'
import { ancestorsOf, navigate, treeItems, visibleItems } from '../../../lib/library/tree'

import type { Axis, LibraryTree } from '../../../api/generated/types.gen'
import type { TreeItem } from '../../../lib/library/tree'

const props = defineProps<{
  axis: Axis
  /** The selected node, `UNSORTED`, or `null` for every work. */
  node: null | string
  tree: LibraryTree | undefined
}>()
const emit = defineEmits<{
  'update:axis': [axis: Axis]
  'select': [node: null | string]
}>()

const root = useTemplateRef<HTMLElement>('root')
const expanded = ref(new Set<string>())
const focused = ref<null | string>(null)

const items = computed<TreeItem[]>(() => {
  const nodes = treeItems(props.tree?.nodes ?? [])
  const unsorted = props.tree?.unsorted
  return unsorted == null
    ? nodes
    : [
        ...nodes,
        {
          id: UNSORTED,
          label: 'Unsorted',
          count: unsorted,
          parent: null,
          level: 1,
          hasChildren: false,
        },
      ]
})
const visible = computed(() => visibleItems(items.value, expanded.value))
// The item that takes the focus when the tree is tabbed into.
const current = computed(
  () =>
    visible.value.find(item => item.id === focused.value)?.id ??
    visible.value.find(item => item.id === props.node)?.id ??
    visible.value[0]?.id,
)

// The selected node's ancestors open, so that it shows.
watch(
  [() => props.node, items],
  ([node]) => {
    if (node !== null) {
      expanded.value = new Set([...expanded.value, ...ancestorsOf(items.value, node)])
    }
  },
  { immediate: true },
)

watch(
  () => props.axis,
  () => {
    expanded.value = new Set()
    focused.value = null
  },
)

function setAxis(event: Event): void {
  const value = event.target instanceof HTMLSelectElement ? event.target.value : ''
  const match = AXES.find(option => option.value === value)
  if (match) {
    emit('update:axis', match.value)
  }
}

function toggle(item: TreeItem): void {
  const open = new Set(expanded.value)
  if (open.has(item.id)) {
    open.delete(item.id)
  } else {
    open.add(item.id)
  }
  expanded.value = open
}

function choose(item: TreeItem): void {
  focused.value = item.id
  emit('select', item.id)
}

async function onKey(event: KeyboardEvent, item: TreeItem): Promise<void> {
  if (event.key === 'Enter' || event.key === ' ') {
    event.preventDefault()
    choose(item)
    return
  }
  const move = navigate(items.value, expanded.value, item.id, event.key)
  if (!move) {
    return
  }
  event.preventDefault()
  expanded.value = move.expanded
  focused.value = move.focus
  await nextTick()
  const nodes = root.value?.querySelectorAll<HTMLElement>('[data-node]') ?? []
  ;[...nodes].find(element => element.dataset.node === move.focus)?.focus()
}
</script>

<template>
  <nav class="axis-tree" aria-label="Browse the library">
    <div class="field">
      <label for="library-axis">Browse by</label>
      <select id="library-axis" :value="axis" @change="setAxis">
        <option v-for="option in AXES" :key="option.value" :value="option.value">
          {{ option.label }}
        </option>
      </select>
    </div>
    <button
      type="button"
      class="every"
      :aria-pressed="node === null ? 'true' : 'false'"
      @click="emit('select', null)"
    >
      Every work
    </button>
    <p v-if="items.length === 0" class="muted">No nodes.</p>
    <ul
      v-else
      ref="root"
      role="tree"
      :aria-label="`Works by ${AXES.find(option => option.value === axis)?.label ?? axis}`"
    >
      <li
        v-for="item in visible"
        :key="item.id"
        role="treeitem"
        :data-node="item.id"
        :aria-level="item.level"
        :aria-expanded="
          item.hasChildren ? (expanded.has(item.id) ? 'true' : 'false') : undefined
        "
        :aria-selected="item.id === node ? 'true' : 'false'"
        :tabindex="item.id === current ? 0 : -1"
        :style="{ paddingInlineStart: `${(item.level - 1) * 1.25 + 0.25}rem` }"
        @click="choose(item)"
        @keydown="event => onKey(event, item)"
      >
        <span
          v-if="item.hasChildren"
          class="twisty"
          aria-hidden="true"
          @click.stop="toggle(item)"
          >{{ expanded.has(item.id) ? '▾' : '▸' }}</span
        >
        <span v-else class="twisty" aria-hidden="true"></span>
        <span class="label">{{ item.label }}</span>
        <span class="count">{{ item.count }}</span>
      </li>
    </ul>
  </nav>
</template>

<style scoped>
.every {
  margin-bottom: 0.5rem;
}

.every[aria-pressed='true'] {
  font-weight: 700;
}

ul {
  margin: 0;
  padding: 0;
  list-style: none;
}

li {
  display: flex;
  gap: 0.25rem;
  align-items: center;
  min-height: 2rem;
  padding-inline-end: 0.25rem;
  border-radius: 0.25rem;
  cursor: pointer;
}

li[aria-selected='true'] {
  background: var(--surface-2);
  font-weight: 700;
}

.twisty {
  display: inline-block;
  width: 1rem;
  text-align: center;
}

.label {
  flex: 1;
}

.count {
  color: var(--text-2);
  font-size: 0.875rem;
}
</style>
