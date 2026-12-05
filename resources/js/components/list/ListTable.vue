<script setup lang="ts">
import { computed } from 'vue'
import ListEmptyAction from './ListEmptyAction.vue'
import TableCell from '../table/TableCell.vue'
import TableSort from '../table/TableSort.vue'
import { useListContext } from './context'
import type { ListRow } from './types'
import { __ } from '../../runtime/i18n'

/**
 * The table of a list (list/index): sortable/filterable header cells, the
 * optional line-number and multi-select columns, one row per record. A row
 * click opens the record (openListRow) — in picker mode the server ticks it.
 */
defineProps<{ selectedRow: number }>()
const emit = defineEmits<{ select: [position: number] }>()

const { screen, list, isSelected, callRow } = useListContext()

const rows = computed(() => (list.value.rows ?? []) as ListRow[])
const columns = computed(() => list.value.columns ?? [])
const multiSelect = computed(() => !!list.value.multiSelect)
const showLineNumbers = computed(() => !!list.value.showLineNumbers)

const visibleIds = computed(() => rows.value.map((row) => row.id).filter((id) => id !== '' && id !== '0'))
const allVisibleSelected = computed(() => visibleIds.value.length > 0 && visibleIds.value.every((id) => isSelected(id)))

function openRow(row: ListRow): void {
    emit('select', row.position)
    callRow('openListRow', row.id)
}

</script>

<template>
    <div class="min-w-full pb-2 align-middle">
        <div>
            <div class="flow-root">
                <div class="-mx-6 -my-2">
                    <div class="inline-block min-w-full py-2 pb-0 align-middle">
                        <table class="min-w-full border-separate border-spacing-0">
                            <thead>
                                <tr>
                                    <th
                                        v-if="showLineNumbers"
                                        scope="col"
                                        class="bg-brand-navi/75 sticky top-0 z-10 w-12 border-r border-b border-gray-300 px-2 py-3.5 backdrop-blur-sm backdrop-filter"
                                    ></th>
                                    <th
                                        v-if="multiSelect"
                                        scope="col"
                                        class="bg-brand-navi/75 sticky top-0 z-10 w-10 border-r border-b border-gray-300 px-3 py-3.5 backdrop-blur-sm backdrop-filter"
                                    >
                                        <div class="flex items-center justify-center">
                                            <input
                                                type="checkbox"
                                                :checked="allVisibleSelected"
                                                :aria-label="__('Select all rows on this page')"
                                                class="text-brand-primary focus:ring-brand-border block h-4 w-4 cursor-pointer rounded border-gray-300"
                                                @click.prevent="screen.call('toggleSelectAllVisible')"
                                            />
                                        </div>
                                    </th>
                                    <TableSort
                                        v-for="column in columns"
                                        :key="`th-${column.field}`"
                                        :column="column"
                                        :sort-field="list.sortField ?? 'id'"
                                        :sort-asc="!!list.sortAsc"
                                    />
                                </tr>
                            </thead>
                            <tbody>
                                <tr
                                    v-for="(row, index) in rows"
                                    :key="`row-${list.listId}-${row.key}`"
                                    :class="['group hover:bg-brand-bg cursor-pointer border border-black/10', { 'bg-gray-100!': selectedRow === row.position }]"
                                    @click="openRow(row)"
                                >
                                    <td v-if="showLineNumbers" class="w-12 border-r border-b border-gray-300 px-2 py-1 text-right text-xs text-gray-400 select-none">
                                        {{ index + 1 }}
                                    </td>
                                    <td v-if="multiSelect" class="w-10 border-r border-b border-gray-300 px-3 py-1 text-center" @click.stop>
                                        <div class="flex items-center justify-center">
                                            <input
                                                type="checkbox"
                                                :checked="isSelected(row.id)"
                                                :aria-label="__('Select row :number', { number: index + 1 })"
                                                class="text-brand-primary focus:ring-brand-border block h-4 w-4 cursor-pointer rounded border-gray-300"
                                                @click.stop.prevent="screen.call('toggleRecordSelection', row.id)"
                                            />
                                        </div>
                                    </td>
                                    <TableCell
                                        v-for="(cell, columnIndex) in row.cells"
                                        :key="`cell-${row.key}-${columnIndex}`"
                                        :cell="cell"
                                        :column="columns[columnIndex]"
                                        :row-id="row.id"
                                        :cell-id="`${list.listId || 'list'}-${columnIndex}-${row.position}`"
                                    />
                                </tr>
                                <tr v-if="rows.length === 0">
                                    <td :colspan="columns.length + (multiSelect ? 1 : 0) + (showLineNumbers ? 1 : 0)" class="border-b border-black/10 px-6 py-12 text-center">
                                        <p class="text-sm text-gray-500">{{ __('No entries yet') }}</p>
                                        <ListEmptyAction v-if="list.emptyAction" :action="list.emptyAction" />
                                    </td>
                                </tr>
                            </tbody>
                            <tfoot v-if="list.summary && list.summary.length > 0">
                                <tr class="bg-gray-50 font-semibold">
                                    <td v-if="showLineNumbers" class="border-t-2 border-r border-b border-gray-300 px-2 py-2"></td>
                                    <td v-if="multiSelect" class="border-t-2 border-r border-b border-gray-300 px-2 py-2"></td>
                                    <td
                                        v-for="(summaryCell, columnIndex) in list.summary"
                                        :key="`summary-${columnIndex}`"
                                        :class="['border-t-2 border-b border-r border-gray-300 py-2 px-1.5 first:pl-6 text-sm', { 'text-right': summaryCell.alignRight }]"
                                    >
                                        <template v-if="summaryCell.text !== null">{{ summaryCell.text }}</template>
                                    </td>
                                </tr>
                            </tfoot>
                        </table>
                    </div>
                </div>
            </div>
        </div>
    </div>
</template>
