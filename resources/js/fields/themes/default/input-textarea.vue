<script setup lang="ts">
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/default/input-textarea */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, placeholder, errors } = useField(props)
</script>

<template>
    <div>
        <InputLabel :for="name" :value="__(label)" :required="required" />

        <textarea
            v-model="model"
            :placeholder="placeholder ? __(placeholder) : undefined"
            :id="name"
            :name="name"
            :rows="field.rows ?? 8"
            class="focus:ring-brand-border block w-full appearance-none rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white py-2 ps-3 pe-3 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 shadow-xs read-only:border-b-zinc-200 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 read-only:shadow-none focus:ring-2 focus:ring-offset-2 focus:outline-none sm:text-sm"
            :readonly="readonly"
        ></textarea>

        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
