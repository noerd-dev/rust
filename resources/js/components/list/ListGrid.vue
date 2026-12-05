<script setup lang="ts">
import { computed } from 'vue'
import Badge from '../ui/Badge.vue'
import CellRenderer from './CellRenderer.vue'
import ListEmptyAction from './ListEmptyAction.vue'
import ListGridControls from './ListGridControls.vue'
import ListPreview from './ListPreview.vue'
import { useListContext } from './context'
import type { GridCard } from './types'
import { __ } from '../../runtime/i18n'

/**
 * Card-grid display mode (list/grid, YAML `displayMode: grid`): the first
 * column with a value is the bold card title, the rest secondary lines, a
 * `preview` column the picture on top. Column filters and the sort control
 * sit in a bar above the cards.
 */
defineProps<{ selectedRow: number }>()
const emit = defineEmits<{ select: [position: number] }>()

const { screen, list, isSelected, callRow } = useListContext()

const cards = computed(() => (list.value.rows ?? []) as GridCard[])
const gridClass = computed(() => list.value.grid?.class ?? 'grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4')

function open(card: GridCard): void {
    emit('select', card.position)
    callRow('openListRow', card.id)
}
</script>

<template>
    <div :class="['min-w-full pb-2 align-middle', { 'pt-4': !list.compact }]">
        <!-- Above the empty state too, so a filter that matches nothing stays clearable. -->
        <ListGridControls />

        <div v-if="cards.length > 0" :class="['grid', gridClass, 'gap-3']">
            <!-- The checkbox sits next to the card button, never inside it (no interactive content in a button). -->
            <div v-for="(card, index) in cards" :key="`grid-${list.listId}-${card.key}`" class="relative flex">
                <div v-if="list.multiSelect" class="absolute top-3 right-3 z-10">
                    <input
                        type="checkbox"
                        :checked="isSelected(card.id)"
                        :aria-label="__('Select row :number', { number: index + 1 })"
                        class="text-brand-primary focus:ring-brand-border block h-4 w-4 cursor-pointer rounded border-gray-300"
                        @click.prevent="screen.call('toggleRecordSelection', card.id)"
                    />
                </div>
                <button
                type="button"
                :class="[
                    'group hover:border-brand-primary relative flex w-full cursor-pointer flex-col items-start gap-1 rounded-lg border bg-white p-4 text-left transition hover:shadow-sm',
                    list.multiSelect && isSelected(card.id) ? 'border-brand-primary' : 'border-gray-200',
                    { 'ring-2 ring-brand-primary': selectedRow === card.position },
                ]"
                @click="open(card)"
            >
                <div v-if="card.preview" class="mb-2 w-full">
                    <ListPreview :preview="card.preview" size="card" />
                </div>
                <template v-for="(cell, cellIndex) in card.cells" :key="cellIndex">
                    <span v-if="cell.renderer" class="text-sm text-gray-500"><CellRenderer :renderer="cell.renderer" /></span>
                    <Badge v-else-if="cell.isBadge" size="xs">{{ cell.text }}</Badge>
                    <span v-else-if="cellIndex === 0" class="group-hover:text-brand-primary font-medium text-gray-900">{{ cell.text }}</span>
                    <span v-else class="text-sm text-gray-500">{{ cell.text }}</span>
                </template>
                <span v-if="card.cells.length === 0 && !card.preview" class="font-medium text-gray-400">&mdash;</span>
            </button>
            </div>
        </div>
        <div v-else class="rounded-lg border border-dashed border-gray-300 px-6 py-12 text-center">
            <p class="text-sm text-gray-500">{{ __('No entries yet') }}</p>
            <ListEmptyAction v-if="list.emptyAction" :action="list.emptyAction" />
        </div>
    </div>
</template>
