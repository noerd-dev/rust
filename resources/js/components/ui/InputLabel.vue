<script setup lang="ts">
import { computed, inject } from 'vue'
import { __ } from '../../runtime/i18n'
import { FIELD_CONTEXT_KEY, unwrap } from './context'
import HelpTooltip from './HelpTooltip.vue'

/**
 * `helpText`, `translatable` and `highlighted` fall back to the field
 * context the surrounding detail block provides, so element components need
 * not forward them.
 */
const props = withDefaults(
    defineProps<{
        value?: string | null
        required?: boolean
        helpText?: string | null
        translatable?: boolean | null
        highlighted?: boolean | null
    }>(),
    { value: null, required: false, helpText: null, translatable: null, highlighted: null },
)

const context = inject(FIELD_CONTEXT_KEY, null)

const resolvedHelpText = computed(() => props.helpText || unwrap(context)?.helpText || null)
const resolvedTranslatable = computed(() => props.translatable ?? !!unwrap(context)?.translatable)
const resolvedHighlighted = computed(() => props.highlighted ?? !!unwrap(context)?.highlighted)
</script>

<template>
    <label class="block font-semibold text-sm leading-6 text-gray-700 pb-2">
        <template v-if="value !== null && value !== undefined">{{ value }}</template>
        <slot v-else />
        <template v-if="required">{{ ' ' }}<span class="text-red-500">*</span></template>
        <HelpTooltip v-if="resolvedHelpText" :text="__(resolvedHelpText)" />
        <HelpTooltip
            v-if="resolvedTranslatable"
            icon="language"
            icon-class="text-sky-500 hover:text-sky-700"
            :text="__('This field is translatable. The value belongs to the language selected in the language switcher.')"
        />
        <HelpTooltip
            v-if="resolvedHighlighted"
            icon="sparkles"
            icon-class="text-amber-500 hover:text-amber-600"
            :text="__('This value was proposed for you. Check it before saving.')"
        />
    </label>
</template>
