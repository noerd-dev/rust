<script setup lang="ts">
import { XMarkIcon } from '@heroicons/vue/20/solid'
import Button from '../ui/Button.vue'
import DateDropdown from '../filters/DateDropdown.vue'
import Picklist from '../filters/Picklist.vue'
import { useListContext } from '../list/context'
import type { FilterChip, HeaderFilterData } from '../list/types'
import { __ } from '../../runtime/i18n'

/**
 * The list's filter controls (table/list-filters): the YAML picklist/date
 * filters, one chip per active Excel-style column filter and the clear-all
 * button — every control `shrink-0`, so the strip scrolls instead of wrapping.
 */
defineProps<{ filters: HeaderFilterData[]; chips: FilterChip[]; hasClearAll: boolean }>()

const { screen } = useListContext()
</script>

<template>
    <template v-for="filter in filters" :key="`list-filter-${filter.column}`">
        <DateDropdown v-if="filter.kind === 'date'" :filter="filter" />
        <Picklist v-else :filter="filter" />
    </template>

    <span
        v-for="chip in chips"
        :key="`column-filter-chip-${chip.field}`"
        class="flex shrink-0 items-center gap-1 rounded-full bg-gray-100 py-0.5 pr-1 pl-2.5 text-xs font-normal whitespace-nowrap text-gray-700"
    >
        <span class="font-medium">{{ chip.label }}:</span>
        <span class="max-w-48 truncate">{{ chip.value }}</span>
        <button type="button" :title="__('Clear filter')" class="rounded-full p-0.5 text-gray-500 hover:bg-gray-200 hover:text-gray-700" @click="screen.call('clearColumnFilter', chip.field)">
            <XMarkIcon class="size-3" />
        </button>
    </span>

    <Button
        v-if="hasClearAll"
        variant="secondary"
        size="sm"
        icon="x-mark"
        type="button"
        class="shrink-0 px-1.5"
        :title="__('Clear all filters')"
        :aria-label="__('Clear all filters')"
        @click="screen.call('clearAllListFilters')"
    />
</template>
