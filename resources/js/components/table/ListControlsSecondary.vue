<script setup lang="ts">
import Button from '../ui/Button.vue'
import ListActionButton from './ListActionButton.vue'
import { useListContext } from '../list/context'
import type { ListHeaderAction } from '../list/types'
import { __ } from '../../runtime/i18n'

/**
 * The secondary list buttons (table/list-controls-secondary): the CSV export
 * (the update endpoint answers with the file, runtime/http.ts downloads it)
 * and every YAML action marked `style: secondary`.
 */
defineProps<{ csv: boolean; actions: ListHeaderAction[] }>()

const { screen } = useListContext()
</script>

<template>
    <Button v-if="csv" variant="secondary" icon="arrow-down-tray" class="h-8 shrink-0" :title="__('Export CSV')" @click="screen.call('exportCsv')">CSV</Button>
    <ListActionButton v-for="action in actions" :key="`list-secondary-action-${action.index}`" :action="action" variant="secondary" />
</template>
