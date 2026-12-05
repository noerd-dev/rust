<script setup lang="ts">
import { useDetailForm, useField } from '../../../composables/useDetailForm'
import NumberedRow from '../../../components/detail/NumberedRow.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/numbered/translatable-textarea: bound to `{name}.{selected language}`. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const form = useDetailForm()
// Translatable textareas are always deferred.
const { model, name, readonly } = useField(
    {
        get field() {
            return { ...props.field, live: false }
        },
    },
    () => `${props.field.name ?? ''}.${form.value.language ?? ''}`,
)
</script>

<template>
    <div :key="name + form.language">
        <NumberedRow :field="field" label-top>
            <textarea
                v-model="model"
                :id="name"
                :name="name"
                :rows="field.rows ?? 8"
                class="block w-full appearance-none rounded-none border border-sky-400 bg-sky-50/30 py-1.5 ps-2 pe-2 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 focus:border-dotted focus:border-sky-600 focus:ring-0 focus:outline-none sm:text-sm"
                :readonly="readonly"
            ></textarea>
        </NumberedRow>
    </div>
</template>
