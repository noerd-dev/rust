<script setup lang="ts">
import { computed, useSlots } from 'vue'
import { usePositionTheme, type PositionTheme } from './types'

/**
 * One position row as a full <tbody>. A theme that
 * numbers its rows gets a leading number cell (the `#` column of the table).
 * The `details` slot renders as a second full-width row beneath; `colspan` is
 * the number of columns declared on the table (positionColumnCount).
 */
const props = withDefaults(
    defineProps<{ theme?: Partial<PositionTheme> | null; number?: number | null; colspan?: number }>(),
    { theme: null, number: null, colspan: 0 },
)

const slots = useSlots()
const hostTheme = usePositionTheme(() => props.theme)
const resolved = computed(() => hostTheme())
const detailsColspan = computed(() => props.colspan + (resolved.value.numbersRows ? 1 : 0))
</script>

<template>
    <tbody>
        <tr :class="resolved.rowClasses">
            <td v-if="resolved.numbersRows" class="w-8 pr-1 pl-2 text-right align-middle text-sm text-zinc-400 tabular-nums">{{ number }}</td>
            <slot />
        </tr>

        <tr v-if="slots.details" :class="resolved.rowClasses">
            <td :colspan="detailsColspan" class="pt-3 pb-8"><slot name="details" /></td>
        </tr>
    </tbody>
</template>
