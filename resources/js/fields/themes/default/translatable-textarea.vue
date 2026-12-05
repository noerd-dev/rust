<script setup lang="ts">
import { __ } from '../../../runtime/i18n'
import { useDetailForm, useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/default/translatable-textarea: bound to `{name}.{selected language}`, always deferred. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const form = useDetailForm()
const { model, name, label, required, readonly, errors } = useField(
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
        <InputLabel :for="name" :value="__(label)" :required="required" />

        <textarea
            v-model="model"
            :id="name"
            :name="name"
            :rows="field.rows ?? 8"
            class="block w-full appearance-none rounded-lg border border-sky-300 border-b-sky-400/70 bg-sky-50/30 py-2 ps-3 pe-3 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 shadow-xs read-only:border-b-sky-300/60 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 read-only:shadow-none focus:ring-2 focus:ring-sky-300 focus:ring-offset-2 focus:outline-none sm:text-sm"
            :readonly="readonly"
        ></textarea>

        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
