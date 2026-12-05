<script setup lang="ts">
import { computed, ref } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'
import Button from '../ui/Button.vue'
import ErrorIndicator from '../ui/ErrorIndicator.vue'
import SuccessIndicator from '../ui/SuccessIndicator.vue'
import type { PageChrome } from './types'

/**
 * The footer buttons of a detail. Delete asks in
 * place (Delete / Cancel), Save calls store(). Both follow the object
 * permissions the server resolved (canSave / canDelete of the chrome).
 */
const props = withDefaults(
    defineProps<{
        showDelete?: boolean | null
        showSave?: boolean | null
        deleteMessage?: string | null
        deleteLabel?: string | null
    }>(),
    { showDelete: null, showSave: null, deleteMessage: null, deleteLabel: null },
)

const screen = useScreen()
const page = computed(() => screen.props.value.page as PageChrome | undefined)
const showButtons = ref(false)

const saveVisible = computed(() => (props.showSave ?? page.value?.showSave ?? true) && (page.value?.canSave ?? true))
const deleteVisible = computed(() => (props.showDelete ?? page.value?.showDelete ?? false) && (page.value?.canDelete ?? true))
const label = computed(() => props.deleteLabel ?? page.value?.deleteLabel ?? __('Delete'))
const deleteError = computed(() => screen.error('delete'))

function confirmDelete(): void {
    if (props.deleteMessage && !window.confirm(props.deleteMessage)) {
        return
    }
    void screen.call('delete')
}
</script>

<template>
    <div class="ml-auto">
        <div class="ml-auto flex gap-2">
            <SuccessIndicator class="mt-2 mr-2" />
            <ErrorIndicator class="mt-2 mr-2" />

            <p v-if="deleteError" class="mt-2 mr-2 text-sm font-medium text-red-700" role="alert" data-noerd-delete-refused>{{ deleteError }}</p>

            <Button v-show="showButtons" key="delete-confirm" variant="danger" @click="confirmDelete">{{ label }}</Button>

            <Button v-show="showButtons" variant="ghost" @click="showButtons = false">{{ __('Cancel') }}</Button>

            <Button v-if="deleteVisible" v-show="!showButtons" key="delete-open" variant="danger" @click="showButtons = true">{{ label }}</Button>

            <Button v-if="saveVisible" loading-target="store" icon="check-circle" @click="screen.call('store')">{{ __('Save') }}</Button>
        </div>
    </div>
</template>
