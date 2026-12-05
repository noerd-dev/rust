<script setup lang="ts">
import ListActionButton from './ListActionButton.vue'
import type { ListHeaderAction } from '../list/types'

/**
 * The primary list buttons (table/list-controls-primary): every YAML action
 * that is not `style: secondary`, on the title row, right-aligned.
 */
defineProps<{ actions: ListHeaderAction[] }>()
</script>

<template>
    <div v-if="actions.length > 0" class="flex shrink-0 gap-2">
        <ListActionButton v-for="action in actions" :key="`list-primary-action-${action.index}`" :action="action" variant="primary" />
    </div>
</template>
