<script setup lang="ts">
import { useField } from '../../../composables/useDetailForm'
import NumberedRow from '../../../components/detail/NumberedRow.vue'
import CurrencyInput from '../../../components/detail/fields/CurrencyInput.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/numbered/input-currency */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { name, readonly } = useField(props)
</script>

<template>
    <NumberedRow :field="field">
        <CurrencyInput
            :name="name"
            :readonly="readonly"
            input-class="aria-invalid:border-red-500 aria-invalid:ring-red-500 w-full border border-zinc-400 rounded-none block read-only:shadow-none appearance-none text-base sm:text-sm py-1.5 h-9 bg-white text-zinc-700 read-only:text-zinc-500 placeholder-zinc-400 read-only:placeholder-zinc-400/70 focus:outline-none focus:ring-0 focus:border-dotted focus:border-zinc-600 text-right"
            before-padding="ps-7 pe-2"
            after-padding="ps-2 pe-7"
            symbol-before-class="pointer-events-none absolute inset-y-0 left-0 flex items-center pl-2 text-sm text-zinc-400"
            symbol-after-class="pointer-events-none absolute inset-y-0 right-0 flex items-center pr-2 text-sm text-zinc-400"
        />
    </NumberedRow>
</template>
