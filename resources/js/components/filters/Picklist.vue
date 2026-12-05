<script setup lang="ts">
import { useListContext } from '../list/context'
import type { HeaderFilterData } from '../list/types'

/**
 * A header filter inside the list's scrolling filter strip (filters/picklist):
 * never shrinks, never wraps. `full` forces a full-width layout for hosts that
 * lay filters out themselves. The choice is written and stored in ONE round
 * trip (the write travels with storeActiveListFilters).
 */
const props = withDefaults(defineProps<{ filter: HeaderFilterData; full?: boolean }>(), { full: false })

const { screen } = useListContext()

function change(event: Event): void {
    screen.set(`listFilters.${props.filter.column}`, (event.target as HTMLSelectElement).value)
    void screen.call('storeActiveListFilters')
}
</script>

<template>
    <select
        :value="filter.value"
        :class="[
            filter.value !== '' ? 'border-brand-primary! border-solid! border-2!' : '',
            full ? 'w-full' : 'min-w-36 max-w-48 shrink-0',
            'truncate rounded-md border border-dashed border-zinc-300 px-3 h-8 py-1 pr-8 text-sm leading-[1.375rem] focus:outline-none focus:ring-2 focus:ring-brand-border',
        ]"
        @change="change"
    >
        <option value="">{{ filter.label }}</option>
        <option v-for="option in filter.options" :key="option.value" :value="option.value">{{ option.label }}</option>
    </select>
</template>
