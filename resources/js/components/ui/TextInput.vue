<script setup lang="ts">
import { useAttrs } from 'vue'

/**
 * Bind with v-model (or pass `value` and listen to
 * input yourself); further attributes fall through to the <input>.
 */
withDefaults(defineProps<{ disabled?: boolean; startField?: boolean }>(), { disabled: false, startField: false })

const model = defineModel<any>({ default: undefined })
const attrs = useAttrs()

function onInput(event: Event): void {
    model.value = (event.target as HTMLInputElement).value
}
</script>

<template>
    <input
        :disabled="disabled"
        :value="model !== undefined ? model : attrs.value"
        class="mt-1 disabled:opacity-50 block w-full py-1.5! px-3 rounded-xs border border-gray-300 shadow-xs focus:outline-none focus:ring-2 focus:ring-brand-border focus:ring-offset-2 text-sm"
        @input="onInput"
    />
</template>
