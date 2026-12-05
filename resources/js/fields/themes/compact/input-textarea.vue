<script setup lang="ts">
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/compact/input-textarea */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, placeholder, errors } = useField(props)
</script>

<template>
    <div class="flex items-start gap-2">
    <InputLabel :for="name" :value="__(label)" :required="required" :title="__(label)" class="w-36 shrink-0 truncate pt-1 pb-0!" />

        <div class="min-w-0 flex-1">
            <textarea
                v-model="model"
                :placeholder="placeholder ? __(placeholder) : undefined"
                :id="name"
                :name="name"
                :rows="field.rows ?? 8"
                class="focus:ring-brand-border block w-full appearance-none rounded-sm border border-zinc-200 bg-white py-1 ps-2 pe-2 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 focus:ring-1 focus:outline-none sm:text-sm"
                :readonly="readonly"
            ></textarea>
            <InputError :messages="errors" class="mt-2" />
        </div>
    </div>
</template>
