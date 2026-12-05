<script setup lang="ts">
import { computed, useAttrs, useSlots } from 'vue'
import { isChecked, nextModel, randomId } from './checkbox-model'

/**
 * An on/off switch for a yes/no setting, bound like a
 * checkbox (v-model boolean). Label and hint on the left, the switch on the
 * right; the default slot replaces the label, the `below` slot holds content
 * that belongs to the row. Attributes other than `class` go to the <input>.
 */
defineOptions({ inheritAttrs: false })

const props = withDefaults(defineProps<{ label?: string | null; description?: string | null; disabled?: boolean; id?: string | null }>(), {
    label: null,
    description: null,
    disabled: false,
    id: null,
})

const model = defineModel<any>({ default: undefined })
const attrs = useAttrs()
const slots = useSlots()
const fallbackId = randomId('toggle')
const inputId = computed(() => props.id ?? fallbackId)
const hasText = computed(() => props.label !== null || props.description !== null || !!slots.default)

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
    <div :class="attrs.class">
        <label
            :for="inputId"
            :class="[
                'group flex items-center gap-6 select-none',
                { 'justify-between': hasText, 'cursor-pointer': !disabled, 'cursor-not-allowed': disabled },
            ]"
        >
            <span v-if="hasText" class="min-w-0 flex-1">
                <span v-if="label !== null" :class="['block text-sm font-medium leading-6', disabled ? 'text-gray-400' : 'text-gray-900']">{{ label }}</span>
                <span v-if="$slots.default" :class="['block text-sm font-medium leading-6', disabled ? 'text-gray-400' : 'text-gray-900']"><slot /></span>
                <span v-if="description !== null" class="mt-0.5 block text-[13px] leading-5 text-gray-500">{{ description }}</span>
            </span>

            <span class="relative inline-flex h-7 w-12 shrink-0 items-center">
                <input
                    v-bind="inputAttrs"
                    :id="inputId"
                    :disabled="disabled"
                    :checked="checked"
                    type="checkbox"
                    role="switch"
                    class="peer sr-only"
                    @change="onChange"
                />

                <!-- Track -->
                <span
                    aria-hidden="true"
                    class="absolute inset-0 rounded-full bg-gray-200 shadow-[inset_0_1px_2px_rgba(15,23,42,0.12)] ring-1 ring-inset ring-gray-900/5 transition-[background-color,box-shadow] duration-300 ease-out group-hover:bg-gray-300 peer-checked:bg-brand-primary peer-checked:shadow-[inset_0_1px_2px_rgba(0,0,0,0.25)] peer-checked:ring-transparent group-hover:peer-checked:bg-brand-primary/90 peer-focus-visible:outline-2 peer-focus-visible:outline-offset-2 peer-focus-visible:outline-brand-primary peer-disabled:opacity-40 group-hover:peer-disabled:bg-gray-200 group-hover:peer-disabled:peer-checked:bg-brand-primary"
                ></span>

                <!-- Knob: springs across, stretches while pressed (iOS-style), shows a check while on -->
                <span
                    aria-hidden="true"
                    class="pointer-events-none absolute top-1 left-1 flex h-5 w-5 items-center justify-center rounded-full bg-white shadow-[0_1px_2px_rgba(15,23,42,0.2),0_2px_6px_rgba(15,23,42,0.12)] transition-[translate,width] duration-300 ease-[cubic-bezier(0.34,1.56,0.64,1)] group-active:w-6 peer-checked:translate-x-5 group-active:peer-checked:translate-x-4 peer-disabled:shadow-none group-active:peer-disabled:w-5 group-active:peer-disabled:peer-checked:translate-x-5"
                >
                    <svg
                        viewBox="0 0 12 12"
                        fill="none"
                        class="h-3 w-3 scale-50 text-brand-primary opacity-0 transition duration-200 group-has-checked:scale-100 group-has-checked:opacity-100"
                    >
                        <path d="M3 6.25 5.1 8.3 9 4" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round" />
                    </svg>
                </span>
            </span>
        </label>

        <div v-if="$slots.below" class="mt-4"><slot name="below" /></div>
    </div>
</template>
