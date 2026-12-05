<script setup lang="ts">
import { computed } from 'vue'
import Button from '../ui/Button.vue'
import ColumnFilter from './ColumnFilter.vue'
import { useListContext } from '../list/context'
import type { ListColumn } from '../list/types'

/**
 * One header cell of a table list (table/table-sort): the sort button of a
 * sortable column (NoerdList::isSortableColumn() decided it on the server),
 * the direction chevron of the active sort and the column filter funnel.
 */
const props = defineProps<{ column: ListColumn; sortField: string; sortAsc: boolean }>()

const { screen } = useListContext()

// Tailwind cannot generate class names at runtime — the YAML `align` maps to literal classes.
const alignClass = computed(() => ({ left: 'text-left', center: 'text-center', right: 'text-right' })[props.column.align] ?? 'text-left')

const style = computed(() => {
    const parts = [`width: ${props.column.widthPercent}%;`]
    if (props.column.minWidth) {
        parts.push(`min-width: ${props.column.minWidth}px;`)
    }

    return parts.join('')
})

function sort(): void {
    void screen.call('sortBy', props.column.field)
}
</script>

<template>
    <th
        :style="style"
        scope="col"
        :class="[
            'group/th',
            alignClass,
            'border-r last:border-r-0 first:pl-6 sticky top-0 z-10 border-b border-gray-300 bg-brand-navi/75 py-3.5 pr-3 pl-2 text-left text-sm font-semibold text-gray-900 backdrop-blur-sm backdrop-filter',
        ]"
    >
        <div class="top-5 flex items-center whitespace-nowrap">
            <template v-if="column.field !== 'action'">
                <template v-if="column.sortable">
                    <button type="button" :class="['text-black', column.align === 'right' ? 'ml-auto pr-2' : '']" @click="sort">
                        {{ column.label }}
                    </button>
                    <Button
                        v-if="sortField === column.field"
                        variant="icon"
                        size="sm"
                        :icon="sortAsc ? 'chevron-up' : 'chevron-down'"
                        type="button"
                        :class="[column.align === 'right' ? 'ml-2' : 'ml-auto', '-my-2! h-5! w-5!']"
                        @click="sort"
                    />
                </template>
                <span v-else :class="['text-black', column.align === 'right' ? 'ml-auto pr-2' : '']"> {{ column.label }} </span>
                <ColumnFilter v-if="column.filter" :field="column.field" :filter="column.filter" :align="column.align" />
            </template>
        </div>
    </th>
</template>
