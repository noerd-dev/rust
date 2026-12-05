<script setup lang="ts">
import { __ } from '../../../runtime/i18n'
import { useDetailForm, useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/compact/translatable-textarea: bound to `{name}.{selected language}`. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const form = useDetailForm()
// Translatable textareas are always deferred.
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
    <div :key="name + form.language" class="flex items-start gap-2">
    <InputLabel :for="name" :value="__(label)" :required="required" :title="__(label)" class="w-36 shrink-0 truncate pt-1 pb-0!" />

        <div class="min-w-0 flex-1">
            <textarea
                v-model="model"
                :id="name"
                :name="name"
                :rows="field.rows ?? 8"
                class="focus:ring-sky-300 block w-full appearance-none rounded-sm border border-sky-300 bg-sky-50/30 py-1 ps-2 pe-2 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 focus:ring-1 focus:outline-none sm:text-sm"
                :readonly="readonly"
            ></textarea>
            <InputError :messages="errors" class="mt-2" />
        </div>
    </div>
</template>
