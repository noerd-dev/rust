<script setup lang="ts">
import type { FieldConfig } from '../../../components/detail/types'

/**
 * forms/spacer: an empty cell the height of a standard field of the theme
 * (spacerClass from the ThemeRegistry), so the following fields keep their slot.
 */
defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
</script>

<template>
    <div aria-hidden="true" class="invisible" :class="field.resolved?.spacerClass ?? ''"></div>
</template>
