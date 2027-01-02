<script setup lang="ts">
import { ChevronRight } from '@lucide/vue'
import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  ref,
  useTemplateRef,
  watch,
} from 'vue'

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

// The space kept between the tree and the bottom of the viewport.
const VIEWPORT_MARGIN_PX = 16

const root = useTemplateRef<HTMLElement>('root')
const pane = useTemplateRef<HTMLElement>('pane')
// The height that fits the tree between its top and the bottom of the viewport, so that its
// whole scrollbar shows wherever the page is scrolled.
const height = ref<null | number>(null)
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

function fit(): void {
  const top = pane.value?.getBoundingClientRect().top
  if (top !== undefined) {
    height.value = globalThis.innerHeight - Math.max(top, 0) - VIEWPORT_MARGIN_PX
  }
}

// The content above the tree, such as the filters once the settings load, moves the tree's top
// after it mounts, so a change of the page's size fits the tree again.
const resized = 'ResizeObserver' in globalThis ? new ResizeObserver(fit) : null

onMounted(() => {
  fit()
  globalThis.addEventListener('scroll', fit, { passive: true })
  globalThis.addEventListener('resize', fit)
  resized?.observe(document.body)
})

onBeforeUnmount(() => {
  globalThis.removeEventListener('scroll', fit)
  globalThis.removeEventListener('resize', fit)
  resized?.disconnect()
})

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
  // As the WAI-ARIA tree pattern has it, Enter selects the node and Space opens or closes it;
  // Space on a node without children selects it.
  if (event.key === 'Enter' || (event.key === ' ' && !item.hasChildren)) {
    event.preventDefault()
    choose(item)
    return
  }
  if (event.key === ' ') {
    event.preventDefault()
    focused.value = item.id
    toggle(item)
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
  <nav
    ref="pane"
    class="axis-tree"
    aria-label="Browse the library"
    :style="height === null ? undefined : { '--tree-height': `${String(height)}px` }"
  >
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
      class="nodes"
      data-test="tree-scroll"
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
          ><ChevronRight :size="14" :stroke-width="2"
        /></span>
        <span v-else class="twisty" aria-hidden="true"></span>
        <span class="label">{{ item.label }}</span>
        <span class="count">{{ item.count }}</span>
      </li>
    </ul>
  </nav>
</template>

<style scoped>
/* The tree's nodes scroll in their own container beside the rows, below the axis switcher, so
   that a node low in a long tree stays in view while the rows change and a scroll over the tree
   leaves the page where it is. */
.axis-tree {
  position: sticky;
  top: calc(var(--appbar-height) + 8px);
  display: flex;
  flex-direction: column;
  max-height: var(--tree-height, calc(100vh - var(--appbar-height) - 24px));
}

.nodes {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
  scrollbar-gutter: stable;
  padding-right: 4px;
}

@media (max-width: 48rem) {
  .axis-tree {
    position: static;
    max-height: 50vh;
  }
}

.every {
  width: 100%;
  margin-bottom: 8px;
  justify-content: flex-start;
}

.every[aria-pressed='true'] {
  border-color: var(--accent);
  background: var(--accent-weak);
  color: var(--accent-ink);
  font-weight: 600;
}

ul {
  margin: 0;
  padding: 0;
  list-style: none;
}

li {
  display: flex;
  gap: 4px;
  align-items: center;
  min-height: 26px;
  padding-inline-end: 6px;
  border-radius: var(--radius-1);
  cursor: pointer;
}

li:hover {
  background: var(--surface-2);
}

li[aria-selected='true'] {
  background: var(--accent-weak);
  color: var(--accent-ink);
  font-weight: 600;
  box-shadow: inset 3px 0 0 var(--accent);
}

li:focus-visible {
  outline-offset: -2px;
}

.twisty {
  display: inline-flex;
  flex: none;
  align-items: center;
  justify-content: center;
  width: 16px;
  color: var(--text-2);
  transition: transform 120ms ease;
}

[aria-expanded='true'] > .twisty {
  transform: rotate(90deg);
}

.label {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.count {
  color: var(--text-2);
  font-family: var(--font-readout);
  font-size: 12px;
}

li[aria-selected='true'] .count {
  color: inherit;
}
</style>
