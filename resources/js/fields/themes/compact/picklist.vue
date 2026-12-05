<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/compact/picklist: options of the screen's picklist provider (resolved on the server). */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, placeholder, errors, resolved } = useField(props)
const options = computed(() => resolved.value.options ?? [])
</script>

<template>
    <div class="flex items-center gap-2">
    <InputLabel :for="name" :value="__(label)" :required="required" :title="__(label)" class="w-36 shrink-0 truncate pb-0!" />

        <div class="min-w-0 flex-1">
            <select v-model="model" class="focus:ring-brand-border block h-7 w-full appearance-none rounded-sm border border-zinc-200 bg-white py-0.5 ps-2 pe-2 text-base text-zinc-700 placeholder-zinc-400 focus:ring-1 focus:outline-none disabled:text-zinc-500 disabled:placeholder-zinc-400/70 sm:text-sm" :disabled="readonly" :id="name">
                <option v-if="placeholder" value="">{{ __(placeholder) }}</option>
                <option v-for="option in options" :key="option.value" :value="String(option.value)">{{ option.label }}</option>
            </select>
            <InputError :messages="errors" class="mt-2" />
        </div>
    </div>
</template>
