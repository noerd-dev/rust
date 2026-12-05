<script setup lang="ts">
import { useField } from '../../../composables/useDetailForm'
import NumberedRow from '../../../components/detail/NumberedRow.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/numbered/input-textarea: label on top of the row. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, readonly } = useField(props)
</script>

<template>
    <NumberedRow :field="field" label-top>
        <textarea
            v-model="model"
            :id="name"
            :name="name"
            :rows="field.rows ?? 8"
            class="block w-full appearance-none rounded-none border border-zinc-400 bg-white py-1.5 ps-2 pe-2 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 focus:border-dotted focus:border-zinc-600 focus:ring-0 focus:outline-none sm:text-sm"
            :readonly="readonly"
        ></textarea>
    </NumberedRow>
</template>
