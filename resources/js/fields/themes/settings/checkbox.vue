<script setup lang="ts">
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputError from '../../../components/ui/InputError.vue'
import Toggle from '../../../components/ui/Toggle.vue'
import { checkboxModel } from '../../../components/detail/fields/checkbox-binding'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/settings/checkbox: a yes/no setting is a switch; the helpText is the row description. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { model, name, label, readonly, errors } = useField(props)
const checked = checkboxModel(model)
</script>

<template>
    <div>
        <Toggle v-model="checked" :id="name" :label="__(label)" :description="field.helpText ? __(field.helpText) : null" :disabled="readonly" />

        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
