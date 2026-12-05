<script setup lang="ts">
import { useField } from '../../../composables/useDetailForm'
import NumberedRow from '../../../components/detail/NumberedRow.vue'
import SelectOptions from '../../../components/detail/fields/SelectOptions.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/numbered/input-select */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, readonly, placeholder } = useField(props)
</script>

<template>
    <NumberedRow :field="field">
        <select v-model="model" class="block h-9 w-full appearance-none rounded-none border border-zinc-400 bg-white py-1 ps-2 pe-2 text-base text-zinc-700 placeholder-zinc-400 focus:border-dotted focus:border-zinc-600 focus:ring-0 focus:outline-none disabled:text-zinc-500 disabled:placeholder-zinc-400/70 sm:text-sm" :disabled="readonly" :id="name">
            <SelectOptions :options="field.options ?? []" :value="model" :placeholder="placeholder" />
        </select>
    </NumberedRow>
</template>
