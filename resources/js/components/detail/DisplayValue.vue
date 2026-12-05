<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../runtime/i18n'
import type { FieldConfig } from './types'

/**
 * One row of a text-only theme
 * (display) — the label left, the value as plain text right. The text is
 * formatted on the server (ListCellFormatter) like a list cell.
 */
const props = defineProps<{ field: FieldConfig }>()

const display = computed(() => props.field.resolved?.display ?? { format: 'text', text: '', phone: '' })
</script>

<template>
    <div class="flex gap-2 text-sm">
        <div class="w-28 shrink-0 truncate text-gray-500" :title="__(field.label ?? '')">{{ __(field.label ?? '') }}</div>
        <div
            class="min-w-0 text-gray-900"
            :class="{ 'whitespace-pre-line': display.format === 'multiline', truncate: display.format !== 'multiline' }"
        >
            <a v-if="display.phone !== ''" :href="`tel:${display.phone}`" class="hover:underline">{{ display.text }}</a>
            <a v-else-if="display.format === 'email' && display.text !== ''" :href="`mailto:${display.text}`" class="hover:underline">{{ display.text }}</a>
            <template v-else>{{ display.text }}</template>
        </div>
    </div>
</template>
