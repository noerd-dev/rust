<script setup lang="ts">
import { computed } from 'vue'
import { useDetailForm, useField } from '../../../composables/useDetailForm'
import NumberedRow from '../../../components/detail/NumberedRow.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/numbered/translatable-text: bound to `{name}.{selected language}`. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const form = useDetailForm()
const { model, name, readonly } = useField(props, () => `${props.field.name ?? ''}.${form.value.language ?? ''}`)
// The YAML type `translatableText` is never a valid HTML input type.
const type = computed(() => (['text', 'email', 'url', 'tel'].includes(props.field.type ?? '') ? props.field.type : 'text'))
</script>

<template>
    <div :key="name + form.language">
        <NumberedRow :field="field">
            <input
                v-model="model"
                :readonly="readonly"
                autocomplete="off"
                class="block h-9 w-full appearance-none rounded-none border border-sky-400 bg-sky-50/30 py-1.5 ps-2 pe-2 text-base text-zinc-700 placeholder-zinc-400 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 focus:border-dotted focus:border-sky-600 focus:ring-0 focus:outline-none sm:text-sm"
                :type="type"
                :id="name"
                :name="name"
            />
        </NumberedRow>
    </div>
</template>
