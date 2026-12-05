<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import type { SelectOption } from '../types'

/**
 * The shared <option> list of every
 * theme's input-select. A select must never display a value the screen does
 * not hold — without a matching option the browser shows the first one, so a
 * null value would silently read as "the first option is selected".
 */
const props = withDefaults(
    defineProps<{
        options?: Array<SelectOption | string | number> | Record<string, unknown> | null
        value?: unknown
        placeholder?: string | null
    }>(),
    { options: () => [], placeholder: null },
)

const rows = computed(() => {
    const list = Array.isArray(props.options) ? props.options : Object.values(props.options ?? {})

    return list.map((option) =>
        option !== null && typeof option === 'object' && 'value' in (option as SelectOption)
            ? { value: String((option as SelectOption).value), label: __(String((option as SelectOption).label)) }
            : // The label is translated, the submitted value never is.
              { value: String(option), label: __(String(option)) },
    )
})

const isEmptySelection = computed(() => props.value === null || props.value === undefined || props.value === '')
const hasUnlistedValue = computed(() => !isEmptySelection.value && !rows.value.some((row) => row.value === String(props.value)))
</script>

<template>
    <option v-if="isEmptySelection || placeholder" value="">{{ placeholder ? __(placeholder) : '' }}</option>
    <option v-if="hasUnlistedValue" :value="String(value)">{{ value }}</option>
    <option v-for="row in rows" :key="row.value" :value="row.value">{{ row.label }}</option>
</template>
