<script setup lang="ts">
import { onBeforeUnmount, onMounted, type Component } from 'vue'
import { closeTopModal, measurePreModalScrollbarWidth, modalLoading, modalOptions, modalPanel, modalReady, modals } from '../store'
import ModalPanel from './ModalPanel.vue'

/**
 * The modal stack: the loading overlay and one panel per open modal. The
 * content of a panel is the host's renderer (`content`), which reports back
 * once the component rendered or failed.
 */
defineProps<{ content: Component }>()

const __ = (key: string) => modalOptions().translate(key)

/**
 * ESC closes the top modal — unless an element inside already handled the
 * key (a dropdown that closes itself calls preventDefault()).
 */
function onKeydown(event: KeyboardEvent): void {
    if (event.key !== 'Escape' || event.defaultPrevented || modals.length === 0) {
        return
    }

    event.preventDefault()
    closeTopModal()
}

onMounted(() => {
    document.addEventListener('keydown', onKeydown)
    window.addEventListener('resize', measurePreModalScrollbarWidth)
    window.addEventListener('scroll', measurePreModalScrollbarWidth, { passive: true })
    measurePreModalScrollbarWidth()
})

onBeforeUnmount(() => {
    document.removeEventListener('keydown', onKeydown)
    window.removeEventListener('resize', measurePreModalScrollbarWidth)
    window.removeEventListener('scroll', measurePreModalScrollbarWidth)
})
</script>

<template>
    <div :aria-busy="modalLoading ? 'true' : 'false'">
        <Transition
            enter-active-class="transition ease-out duration-150"
            enter-from-class="opacity-0"
            enter-to-class="opacity-100"
            leave-active-class="transition ease-in duration-100"
            leave-from-class="opacity-100"
            leave-to-class="opacity-0"
        >
            <div v-if="modalLoading" class="pointer-events-none fixed inset-0 z-[60] flex items-center justify-center" role="status">
                <span class="sr-only">{{ __('Loading') }}</span>
                <svg class="h-10 w-10 animate-spin text-gray-400" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" aria-hidden="true">
                    <circle class="opacity-25" cx="12" cy="12" r="10" stroke="currentColor" stroke-width="4"></circle>
                    <path class="opacity-75" fill="currentColor" d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"></path>
                </svg>
            </div>
        </Transition>

        <Teleport to="body">
            <div v-for="modal in modals" :key="modal.key">
                <component :is="modalPanel ?? ModalPanel" :modal="modal">
                    <component :is="content" :modal="modal" @ready="modalReady(modal.key)" @failed="modalReady(modal.key, true)" />
                </component>
            </div>
        </Teleport>
    </div>
</template>
