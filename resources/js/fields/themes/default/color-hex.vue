<script setup lang="ts">
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/default/color-hex: the hex text plus a color picker writing the same value. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, placeholder, errors } = useField(props)
</script>

<template>
    <div>
        <InputLabel :for="name" :value="__(label)" :required="required" />

        <div class="flex gap-2">
            <input
                v-model="model"
                :readonly="readonly"
                class="focus:ring-brand-border block h-8 flex-1 appearance-none rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white py-2 ps-3 pe-3 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 shadow-xs read-only:border-b-zinc-200 read-only:text-zinc-500 read-only:placeholder-zinc-400/70 read-only:shadow-none focus:ring-2 focus:ring-offset-2 focus:outline-none sm:text-sm"
                type="text"
                :id="name"
                :name="name"
                :placeholder="placeholder ? __(placeholder) : '#000000'"
                maxlength="7"
            />
            <input
                :disabled="readonly"
                type="color"
                class="h-9 w-12 cursor-pointer rounded-lg border border-zinc-200 border-b-zinc-300/80 p-0.5 disabled:cursor-not-allowed"
                :value="model || '#000000'"
                @input="model = ($event.target as HTMLInputElement).value"
            />
        </div>
        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
