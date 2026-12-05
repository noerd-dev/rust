<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { usePositionTheme, type PositionColumnData, type PositionTheme } from './types'

/**
 * The header of a position table (label + width of
 * every resolved column, a trailing empty action header unless `actions` is
 * false, a leading `#` in a theme that numbers its rows); rows go in the slot.
 */
const props = withDefaults(
    defineProps<{ theme?: Partial<PositionTheme> | null; columns?: PositionColumnData[]; actions?: boolean }>(),
    { theme: null, columns: () => [], actions: true },
)

const hostTheme = usePositionTheme(() => props.theme)
const resolved = computed(() => hostTheme())
const headers = computed(() => {
    const list = props.columns.map((column) => ({ label: String(column.label ?? ''), class: String(column.width ?? '') }))
    return props.actions ? [...list, { label: '', class: '' }] : list
})
</script>

<template>
    <table :class="resolved.tableClasses">
        <thead class="text-left text-sm font-medium text-gray-700">
            <tr>
                <th v-if="resolved.numbersRows" scope="col" class="w-8 text-right text-zinc-400" :class="resolved.headCellClasses">#</th>
                <th v-for="(header, index) in headers" :key="index" scope="col" :class="`${header.class} ${resolved.headCellClasses}`.trim()">
                    {{ header.label === '' ? '' : __(header.label) }}
                </th>
            </tr>
        </thead>

        <slot />
    </table>
</template>
