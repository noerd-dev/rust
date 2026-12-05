<script setup lang="ts">
import { computed, useAttrs } from 'vue'
import { isChecked, nextModel, randomId } from './checkbox-model'

/**
 * The input with its label (the default slot). The
 * attributes other than `class` go to the <input>.
 */
defineOptions({ inheritAttrs: false })

const props = withDefaults(defineProps<{ disabled?: boolean; id?: string | null }>(), { disabled: false, id: null })

const model = defineModel<any>({ default: undefined })
const attrs = useAttrs()
const inputId = computed(() => props.id ?? fallbackId)
const fallbackId = randomId('checkbox')

const inputAttrs = computed(() => {
    const { class: _class, ...rest } = attrs

    return rest
})

const checked = computed(() => isChecked(model.value, attrs.value, attrs.checked))

function onChange(event: Event): void {
    model.value = nextModel(model.value, attrs.value, (event.target as HTMLInputElement).checked)
}
</script>

<template>
    <div class="relative my-auto flex items-start">
        <div class="flex h-6 items-center">
            <input
                v-bind="inputAttrs"
                :id="inputId"
                :disabled="disabled"
                :checked="checked"
                type="checkbox"
                class="text-brand-primary focus:ring-brand-border h-4 w-4 cursor-pointer rounded-sm border border-gray-400"
                @change="onChange"
            />
        </div>
        <div class="ml-3 text-sm leading-6">
            <label :for="inputId" class="cursor-pointer font-medium text-gray-900"><slot /></label>
        </div>
    </div>
</template>
