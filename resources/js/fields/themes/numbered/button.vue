<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import { useScreen } from '../../../composables/useScreen'
import Button from '../../../components/ui/Button.vue'
import NumberedRow from '../../../components/detail/NumberedRow.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/numbered/button: a numbered row without label; the button classes come from the injected theme. */
const props = defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
const screen = useScreen()
const method = computed(() => props.field.resolved?.method ?? String(props.field.name ?? '').replace(/[^A-Za-z0-9_]/g, ''))
const rowField = computed(() => ({ ...props.field, label: '' }))
</script>

<template>
    <NumberedRow :field="rowField">
        <Button v-if="field.readonly" disabled type="button"> {{ __(field.label ?? '') }} </Button>
        <Button v-else type="button" @click="screen.call(method)"> {{ __(field.label ?? '') }} </Button>
    </NumberedRow>
</template>
