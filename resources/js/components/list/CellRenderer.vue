<script setup lang="ts">
import { computed } from 'vue'
import { cellRenderer } from './context'
import type { CellRendererData } from './types'

/**
 * A registered `cell:` renderer (ListCellRendererRegistry key). It receives
 * the raw value, the text formatted by
 * the column type, the whole row and the column. Without a Vue renderer for
 * the key the formatted text shows.
 */
const props = defineProps<{ renderer: CellRendererData }>()

const component = computed(() => cellRenderer(props.renderer))
</script>

<template>
    <component :is="component" v-if="component" :value="renderer.value" :text="renderer.text" :row="renderer.row" :column="renderer.column" />
    <template v-else>{{ renderer.text }}</template>
</template>
