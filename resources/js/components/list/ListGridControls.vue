<script setup lang="ts">
import { computed } from 'vue'
import { ArrowsUpDownIcon, BarsArrowDownIcon, BarsArrowUpIcon, ChevronDownIcon, ChevronUpIcon } from '@heroicons/vue/24/outline'
import ActionMenu from '../ui/ActionMenu.vue'
import ActionMenuItem from '../ui/ActionMenuItem.vue'
import ActionMenuSeparator from '../ui/ActionMenuSeparator.vue'
import ColumnFilter from '../table/ColumnFilter.vue'
import { useListContext } from './context'
import { __ } from '../../runtime/i18n'

/**
 * The control bar of a grid list (list/grid-controls): the labeled column
 * filters on the left, the sort dropdown pushed to the right. Compact grid
 * lists render no bar at all.
 */
const { screen, list } = useListContext()

const grid = computed(() => list.value.grid)
const sortField = computed(() => list.value.sortField ?? 'id')
const sortAsc = computed(() => !!list.value.sortAsc)

// Only labeled when the active sort is one of the YAML columns — `id` has no column to name.
const activeSortColumn = computed(() => grid.value?.sortColumns.find((column) => column.field === sortField.value) ?? null)
</script>

<template>
    <div v-if="grid && (grid.filters.length > 0 || grid.sortColumns.length > 0)" class="mb-4 flex flex-wrap items-center gap-2">
        <ColumnFilter v-for="item in grid.filters" :key="`grid-filter-${item.field}`" :field="item.field" :filter="item.filter" :filter-label="item.label" />

        <ActionMenu
            v-if="grid.sortColumns.length > 0"
            :key="`grid-sort-${list.listId}`"
            width="w-56"
            wrapper-class="relative ml-auto"
            :anchor="true"
            panel-class="text-left font-normal whitespace-normal"
        >
            <template #trigger="{ open, toggle }">
                <button
                    type="button"
                    :aria-expanded="open"
                    aria-haspopup="true"
                    :title="__('Sort by')"
                    class="inline-flex cursor-pointer items-center gap-1 rounded-md border border-gray-300 px-2 py-1 text-sm text-gray-600 hover:border-gray-400 hover:text-gray-900"
                    @click="toggle"
                >
                    <template v-if="activeSortColumn">
                        <BarsArrowUpIcon v-if="sortAsc" class="size-3.5" />
                        <BarsArrowDownIcon v-else class="size-3.5" />
                        <span>{{ __('Sort by') }}: {{ activeSortColumn.label }}</span>
                    </template>
                    <template v-else>
                        <ArrowsUpDownIcon class="size-3.5" />
                        <span>{{ __('Sort by') }}</span>
                    </template>
                </button>
            </template>

            <ActionMenuItem
                v-for="column in grid.sortColumns"
                :key="`grid-sort-${column.field}`"
                :active="column.field === sortField"
                class="justify-between"
                @click="screen.call('sortBy', column.field)"
            >
                <span>{{ column.label }}</span>
                <template v-if="column.field === sortField">
                    <ChevronUpIcon v-if="sortAsc" class="size-3.5" />
                    <ChevronDownIcon v-else class="size-3.5" />
                </template>
            </ActionMenuItem>

            <ActionMenuSeparator />

            <ActionMenuItem :active="sortAsc === true" @click="screen.call('setSortDirection', true)">{{ __('Ascending') }}</ActionMenuItem>
            <ActionMenuItem :active="sortAsc === false" @click="screen.call('setSortDirection', false)">{{ __('Descending') }}</ActionMenuItem>
        </ActionMenu>
    </div>
</template>
