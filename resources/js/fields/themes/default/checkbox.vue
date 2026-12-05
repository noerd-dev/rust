<script setup lang="ts">
import { computed, inject } from 'vue'
import { __ } from '../../../runtime/i18n'
import { FIELD_CONTEXT_KEY, unwrap } from '../../../components/ui/context'
import { useField } from '../../../composables/useDetailForm'
import InputError from '../../../components/ui/InputError.vue'
import HelpTooltip from '../../../components/ui/HelpTooltip.vue'
import { checkboxModel } from '../../../components/detail/fields/checkbox-binding'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/default/checkbox: a raw label (classes differ from InputLabel), helpText explicit. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, required, readonly, errors } = useField(props)
const checked = checkboxModel(model)

// The block's field context carries the helpText the server trimmed and translated.
const context = inject(FIELD_CONTEXT_KEY, null)
const helpText = computed(() => unwrap(context)?.helpText ?? null)
</script>

<template>
    <div class="mt-auto flex h-full">
        <div class="relative my-auto flex items-start">
            <div class="flex h-6 items-center">
                <input
                    v-model="checked"
                    :disabled="readonly"
                    :id="name"
                    type="checkbox"
                    class="text-brand-primary focus:ring-brand-border h-4 w-4 rounded-sm border border-gray-300"
                />
            </div>
            <div class="ml-3 text-sm leading-6">
                <label :for="name" class="font-medium text-gray-900">
                    {{ __(label) }}
                    <span v-if="required" class="text-red-500">*</span>
                    <HelpTooltip v-if="helpText" :text="helpText" />
                </label>
            </div>
        </div>

        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
