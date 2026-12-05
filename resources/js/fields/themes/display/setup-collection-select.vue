<script setup lang="ts">
import DisplayValue from '../../../components/detail/DisplayValue.vue'
import type { FieldConfig } from '../../../components/detail/types'

/** themes/display/setup-collection-select: read-only value, formatted on the server (field.resolved.display). */
defineProps<{ field: FieldConfig; extra?: Record<string, any> }>()
</script>

<template>
    <DisplayValue :field="field" />
</template>
