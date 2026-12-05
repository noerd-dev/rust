<script setup lang="ts">
import { __ } from '../../../runtime/i18n'
import { useField } from '../../../composables/useDetailForm'
import InputLabel from '../../../components/ui/InputLabel.vue'
import InputError from '../../../components/ui/InputError.vue'
import TiptapEditor from '../../../components/detail/fields/TiptapEditor.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/default/rich-text: the tiptap editor bound to the field. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const { name, label, readonly, errors } = useField(props)
</script>

<template>
    <div>
        <InputLabel :for="name" :value="__(label)" />

        <TiptapEditor :field="name" :readonly="readonly" :placeholders="field.placeholders ?? null" />

        <InputError :messages="errors" class="mt-2" />
    </div>
</template>
