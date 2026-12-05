<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/default/picklist: options of the screen's picklist provider (resolved on the server). */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, placeholder, errors, resolved } = useField(props)
const options = computed(() => resolved.value.options ?? [])
</script>

<template>
    <div>
        <InputLabel :for="name" :value="__(label)" :required="required" />
        <select
            v-model="model"
            class="focus:ring-brand-border block h-8 w-full appearance-none rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white py-1 ps-3 pe-3 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 shadow-xs focus:ring-2 focus:ring-offset-2 focus:outline-none disabled:border-b-zinc-200 disabled:text-zinc-500 disabled:placeholder-zinc-400/70 disabled:shadow-none sm:text-sm"
            :disabled="readonly"
            :id="name"
        >
            <option v-if="placeholder" value="">{{ __(placeholder) }}</option>
            <option v-for="option in options" :key="option.value" :value="String(option.value)">{{ option.label }}</option>
        </select>
        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
