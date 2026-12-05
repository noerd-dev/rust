<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useDetailForm, useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import TiptapEditor from '../../../components/detail/fields/TiptapEditor.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/default/translatable-rich-text: the editor bound to `{name}.{selected language}`. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const form = useDetailForm()
const { name, label, required, readonly, errors } = useField(props)
const path = computed(() => `${name.value}.${form.value.language ?? ''}`)
</script>

<template>
    <div :key="name + form.language">
        <InputLabel :for="name" :value="__(label)" :required="required" />

        <div class="overflow-hidden rounded-lg border border-sky-300 bg-sky-50/30">
            <TiptapEditor :key="path" :field="path" :readonly="readonly" :has-error="errors.length > 0" />
        </div>

        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
