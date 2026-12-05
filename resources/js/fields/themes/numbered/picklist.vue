<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import NumberedRow from '../../../components/detail/NumberedRow.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/numbered/picklist */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, readonly, placeholder, resolved } = useField(props)
const options = computed(() => resolved.value.options ?? [])
</script>

<template>
    <NumberedRow :field="field">
        <select v-model="model" class="block h-9 w-full appearance-none rounded-none border border-zinc-400 bg-white py-1 ps-2 pe-2 text-base text-zinc-700 placeholder-zinc-400 focus:border-dotted focus:border-zinc-600 focus:ring-0 focus:outline-none disabled:text-zinc-500 disabled:placeholder-zinc-400/70 sm:text-sm" :disabled="readonly" :id="name">
            <option v-if="placeholder" value="">{{ __(placeholder) }}</option>
            <option v-for="option in options" :key="option.value" :value="String(option.value)">{{ option.label }}</option>
        </select>
    </NumberedRow>
</template>
