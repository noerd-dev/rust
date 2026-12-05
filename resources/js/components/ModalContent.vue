<script setup lang="ts">
import { retargetModal, type ModalEntry } from '@noerd/modal-vue'
import { onBeforeUnmount, watch, type WatchHandle } from 'vue'
import type { ScreenInstance } from '../runtime/screen'
import NoerdScreen from './NoerdScreen.vue'

/**
 * The content of a modal panel: the screen the modal names, mounted with
 * the modal's arguments. Its #[Url] properties write into the address bar
 * (the stack clears them again on close) — unless the modal shows the
 * record's own route URL: that URL stands for the modal, and a screen
 * parameter added after its mount (`?customerId=…`) would only clutter it.
 * A record created in such a modal moves that URL to the new record.
 */
const props = defineProps<{ modal: ModalEntry }>()
const emit = defineEmits<{ ready: []; failed: [] }>()

// Created after an await (the screen loads first), so outside the setup scope:
// Vue would never stop it by itself.
let stopWatching: WatchHandle | null = null
onBeforeUnmount(() => stopWatching?.())

function ready(screen: ScreenInstance): void {
    emit('ready')
    stopWatching?.()
    stopWatching = null

    if (!props.modal.url) {
        return
    }

    stopWatching = watch(
        () => screen.state.modelId,
        (modelId, previous) => {
            if (modelId && !previous && modelId !== props.modal.arguments.modelId) {
                void retargetModal(props.modal.key, { ...props.modal.arguments, modelId })
            }
        },
    )
}
</script>

<template>
    <NoerdScreen :name="modal.component" :params="modal.arguments" :sync-url="!modal.url" @ready="ready" @failed="emit('failed')" />
</template>
