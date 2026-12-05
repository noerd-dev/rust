<script setup lang="ts">
import { useField } from '../../../composables/useDetailForm'
import NumberedRow from '../../../components/detail/NumberedRow.vue'
import { checkboxModel } from '../../../components/detail/fields/checkbox-binding'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/numbered/checkbox: the row label names the field; the slot shows only the checkbox. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, readonly } = useField(props)
const checked = checkboxModel(model)
</script>

<template>
    <NumberedRow :field="field">
        <div class="flex h-9 items-center">
            <input
                v-model="checked"
                :disabled="readonly"
                :id="name"
                type="checkbox"
                class="text-brand-primary focus:ring-brand-border h-4 w-4 rounded-none border border-zinc-400"
            />
        </div>
    </NumberedRow>
</template>
