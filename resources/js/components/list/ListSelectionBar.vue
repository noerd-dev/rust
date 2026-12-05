<script setup lang="ts">
import { computed } from 'vue'
import Button from '../ui/Button.vue'
import { bus } from '../../runtime/bus'
import { useListContext } from './context'
import type { BulkActionData } from './types'
import { __ } from '../../runtime/i18n'

/**
 * The footer of a multi-select list: in picker mode Cancel / Apply selection
 * (confirmRecordSelection hands the ids back to the opener), otherwise the
 * YAML bulk actions for the current selection.
 */
defineProps<{ mode: 'picker' | 'bulk' }>()

const { screen, list } = useListContext()

const selectedCount = computed(() => ((screen.state.selectedRecordIds ?? []) as unknown[]).length)
// deleteSelected and runResourceBulkAction report refused rows; those stay ticked.
const deleteError = computed(() => screen.error('deleteSelected') ?? screen.error('resourceAction'))

function runBulkAction(action: BulkActionData): void {
    if (action.confirm && !window.confirm(action.confirm)) {
        return
    }

    void screen.call(action.method, ...action.params)
}

</script>

<template>
    <div class="flex w-full items-center gap-3">
        <span class="text-sm text-gray-600">{{ selectedCount }} {{ __('selected') }}</span>
        <template v-if="mode === 'picker'">
            <div class="ml-auto flex items-center gap-2">
                <Button variant="secondary" @click="bus.dispatch('closeTopModal')">{{ __('Cancel') }}</Button>
                <Button variant="primary" @click="screen.call('confirmRecordSelection')">{{ __('Apply selection') }}</Button>
            </div>
        </template>
        <template v-else>
            <span v-if="deleteError" class="text-sm text-red-600" role="alert">{{ deleteError }}</span>
            <div class="ml-auto flex items-center gap-2">
                <Button
                    v-for="(action, index) in list.bulkActions ?? []"
                    :key="`bulk-action-${index}`"
                    :variant="action.variant"
                    :icon="action.heroicon"
                    @click="runBulkAction(action)"
                >
                    {{ action.label }}
                </Button>
            </div>
        </template>
    </div>
</template>
