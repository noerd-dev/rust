<script setup lang="ts">
import { useAttrs } from 'vue'

/**
 * A <select> around the <option>s of the default
 * slot. Bind with v-model; an option's `:value` keeps its type.
 */
withDefaults(defineProps<{ disabled?: boolean; startField?: boolean }>(), { disabled: false, startField: false })

const model = defineModel<any>({ default: undefined })
const attrs = useAttrs()

function onChange(event: Event): void {
    const select = event.target as HTMLSelectElement
    const option = select.selectedOptions[0] as (HTMLOptionElement & { _value?: unknown }) | undefined

    model.value = option && '_value' in option ? option._value : select.value
}
</script>

<template>
    <select
        :id="startField ? 'component-start-field' : (attrs.id as string | undefined)"
        :disabled="disabled"
        :value="model !== undefined ? model : attrs.value"
        class="mt-1 disabled:opacity-50 block w-full py-1.5 border px-3 rounded-sm border-gray-300 shadow-xs focus:border-brand-border focus:ring-brand-border sm:text-sm"
        @change="onChange"
    >
        <slot />
    </select>
</template>
