<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, provide, ref, watch } from 'vue'
import { closeTopModal, isTopModal, modalDepth, modalFullscreen, modalOptions, toggleFullscreen, type ModalEntry } from '../store'
import { MODAL_CONTEXT, type ModalContext } from '../context'
import { createFocusTrap, type FocusTrap } from '../focus-trap'

/**
 * One panel of the stack: backdrop (first panel only), depth scaling,
 * fullscreen and close controls, focus trap.
 */
const props = defineProps<{ modal: ModalEntry }>()

const __ = (key: string) => modalOptions().translate(key)

const isRight = computed(() => props.modal.position === 'right')
const isNarrow = computed(() => props.modal.size === 'narrow')
const isStacked = computed(() => props.modal.iteration > 1)
const forceFullscreen = computed(() => props.modal.forceFullscreen)
const topModal = computed(() => isTopModal(props.modal))
const depth = computed(() => (forceFullscreen.value ? 0 : modalDepth(props.modal)))
const fullscreen = computed(() => forceFullscreen.value || modalFullscreen.value)
const modalControlsClass = computed(() => (forceFullscreen.value || isNarrow.value ? 'mr-12' : 'mr-20'))

const panelId = `noerd-modal-${props.modal.key}`
const titleId = `${panelId}-title`

const panelClass = computed(() => {
    if (fullscreen.value) {
        return 'sm:max-w-full sm:min-h-[100dvh] sm:max-h-[100dvh] sm:rounded-none'
    }

    return isNarrow.value
        ? 'sm:max-w-lg sm:min-h-0 sm:max-h-[calc(100dvh-7rem)] sm:rounded'
        : 'sm:max-w-7xl sm:min-h-0 sm:max-h-[calc(100dvh-7rem)] sm:rounded'
})

const rightClass = computed(() => (fullscreen.value ? 'max-w-full' : isNarrow.value ? 'max-w-lg' : 'max-w-7xl'))

const depthClass = computed(() => {
    switch (true) {
        case depth.value === 1:
            return 'scale-[0.97]'
        case depth.value === 2:
            return 'scale-[0.94]'
        case depth.value === 3:
            return 'scale-[0.91]'
        case depth.value === 4:
            return 'scale-[0.88]'
        case depth.value >= 5:
            return 'scale-[0.85]'
        default:
            return ''
    }
})

/**
 * The contract the core reads (modal title, page header, list header).
 */
const context: ModalContext = {
    isModal: true,
    isRight: isRight.value,
    modalControlsClass: modalControlsClass.value,
    modalTitleId: titleId,
    modalFullscreen: fullscreen,
    modalKey: props.modal.key,
}
provide(MODAL_CONTEXT, context)

const dialog = ref<HTMLElement | null>(null)
const body = ref<HTMLElement | null>(null)
let trap: FocusTrap | null = null

const FOCUSABLE_INPUT = 'input:not([type=hidden]):not([disabled]), textarea:not([disabled]), select:not([disabled])'
const FOCUS_WAIT = 2000

/**
 * Put the cursor into the first field. The content of a modal is loaded
 * after the panel opened, so wait (briefly) until it has rendered one —
 * unless the user moved the focus somewhere else in the meantime.
 */
function focusFirstInput(): void {
    const started = Date.now()

    const attempt = (): void => {
        const active = document.activeElement
        if (active && active !== document.body && body.value?.contains(active) && active.matches(FOCUSABLE_INPUT)) {
            return
        }

        const element = body.value?.querySelector<HTMLElement>(FOCUSABLE_INPUT)
        if (element) {
            element.focus()

            return
        }

        if (props.modal.open && Date.now() - started < FOCUS_WAIT) {
            setTimeout(attempt, 50)
        }
    }

    setTimeout(attempt, 150)
}

watch(
    () => props.modal.open,
    async (open) => {
        if (open) {
            await nextTick()
            if (dialog.value && !trap) {
                trap = createFocusTrap(dialog.value)
                trap.activate()
            }
            focusFirstInput()
        } else {
            trap?.deactivate()
        }
    },
    { immediate: true },
)

watch(topModal, (isTop) => {
    if (isTop) {
        trap?.unpause()
    } else {
        trap?.pause()
    }
})

onBeforeUnmount(() => trap?.deactivate())
</script>

<template>
    <div
        class="fixed inset-0 z-50 ml-auto flex w-full transition-opacity"
        :class="[
            isRight ? 'justify-end' : '',
            modal.open ? 'opacity-100 duration-300 ease-out' : 'opacity-0 duration-300 ease-in',
        ]"
    >
        <!-- Overlay -->
        <div aria-hidden="true" class="fixed inset-0" :class="{ 'bg-gray-800/50': !isStacked }"></div>

        <!-- Panel (right position) -->
        <div
            v-if="isRight"
            :id="panelId"
            :data-modal="modal.component"
            class="relative h-[100dvh] w-full transform items-start justify-end transition"
            :class="modal.open ? 'translate-x-0 duration-200 ease-out' : 'translate-x-full duration-200 ease-in'"
        >
            <div
                ref="dialog"
                role="dialog"
                aria-modal="true"
                :aria-labelledby="titleId"
                :aria-label="__('Dialog')"
                class="relative ml-auto h-[100dvh] max-w-full origin-right bg-white text-gray-900 shadow-sm transition-all duration-200 ease-out"
                :class="rightClass"
            >
                <div v-if="!topModal" class="pointer-events-none absolute inset-0 z-[51] bg-gray-800/20"></div>

                <button
                    v-if="!forceFullscreen && !isNarrow"
                    type="button"
                    class="absolute! top-4 right-0 my-auto mt-2 mr-16 hidden! inline-flex h-8 w-8 cursor-pointer items-center justify-center rounded-sm border! border-gray-300! text-gray-700 transition hover:bg-gray-100 focus:ring-2 focus:ring-offset-2 focus:outline-hidden sm:flex!"
                    @click.prevent="toggleFullscreen()"
                >
                    <span class="sr-only">{{ __('Toggle fullscreen') }}</span>
                    <svg v-if="modalFullscreen" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-4 w-4">
                        <path stroke-linecap="round" stroke-linejoin="round" d="M9 9V4.5M9 9H4.5M9 9 3.75 3.75M9 15v4.5M9 15H4.5M9 15l-5.25 5.25M15 9h4.5M15 9V4.5M15 9l5.25-5.25M15 15h4.5M15 15v4.5m0-4.5 5.25 5.25" />
                    </svg>
                    <svg v-else xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-4 w-4">
                        <path stroke-linecap="round" stroke-linejoin="round" d="M3.75 3.75v4.5m0-4.5h4.5m-4.5 0L9 9m11.25-5.25v4.5m0-4.5h-4.5m4.5 0L15 9m5.25 11.25v-4.5m0 4.5h-4.5m4.5 0L15 15M3.75 20.25v-4.5m0 4.5h4.5m-4.5 0L9 15" />
                    </svg>
                </button>

                <!-- Close Button -->
                <button
                    type="button"
                    class="absolute! top-4 right-0 my-auto mt-2 mr-6 inline-flex h-8 w-8 cursor-pointer items-center justify-center rounded-sm border! border-gray-300! text-gray-600! transition hover:bg-gray-100 focus:ring-2 focus:ring-offset-2 focus:outline-hidden"
                    @click="closeTopModal()"
                >
                    <span class="sr-only">{{ __('Close modal') }}</span>
                    <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-4 w-4">
                        <path stroke-linecap="round" stroke-linejoin="round" d="M6 18 18 6M6 6l12 12" />
                    </svg>
                </button>

                <div ref="body" class="h-full overflow-y-auto p-6 pt-12">
                    <slot />
                </div>
            </div>
        </div>

        <!-- Panel (center position) -->
        <div
            v-else
            :id="panelId"
            :data-modal="modal.component"
            class="relative my-0 h-[100dvh] w-full transform items-start justify-center transition"
            :class="modal.open ? 'translate-y-0 duration-100 ease-out' : modal.closing ? 'translate-y-full duration-100 ease-in' : 'translate-y-1/2'"
        >
            <div
                ref="dialog"
                role="dialog"
                aria-modal="true"
                :aria-labelledby="titleId"
                :aria-label="__('Dialog')"
                class="relative mx-auto h-[100dvh] max-w-full origin-top rounded-none bg-white text-gray-900 shadow-sm transition-all duration-200 ease-out sm:absolute sm:top-1/2 sm:left-1/2 sm:h-auto sm:w-full sm:-translate-x-1/2 sm:-translate-y-1/2"
                :class="[panelClass, depthClass]"
            >
                <div v-if="!topModal" class="pointer-events-none absolute inset-0 z-[51] bg-gray-800/20"></div>

                <button
                    v-if="!forceFullscreen && !isNarrow"
                    type="button"
                    class="absolute! top-4 right-0 my-auto mt-2 mr-16 hidden! inline-flex h-8 w-8 cursor-pointer items-center justify-center rounded-sm border! border-gray-300! text-gray-700 transition hover:bg-gray-100 focus:ring-2 focus:ring-offset-2 focus:outline-hidden sm:flex!"
                    @click.prevent="toggleFullscreen()"
                >
                    <span class="sr-only">{{ __('Toggle fullscreen') }}</span>
                    <svg v-if="modalFullscreen" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-4 w-4">
                        <path stroke-linecap="round" stroke-linejoin="round" d="M9 9V4.5M9 9H4.5M9 9 3.75 3.75M9 15v4.5M9 15H4.5M9 15l-5.25 5.25M15 9h4.5M15 9V4.5M15 9l5.25-5.25M15 15h4.5M15 15v4.5m0-4.5 5.25 5.25" />
                    </svg>
                    <svg v-else xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="h-4 w-4">
                        <path stroke-linecap="round" stroke-linejoin="round" d="M3.75 3.75v4.5m0-4.5h4.5m-4.5 0L9 9m11.25-5.25v4.5m0-4.5h-4.5m4.5 0L15 9m5.25 11.25v-4.5m0 4.5h-4.5m4.5 0L15 15M3.75 20.25v-4.5m0 4.5h4.5m-4.5 0L9 15" />
                    </svg>
                </button>

                <!-- Close Button -->
                <button
                    type="button"
                    class="absolute! top-4 right-0 my-auto mt-2 mr-6 inline-flex h-8 w-8 cursor-pointer items-center justify-center rounded-sm border! border-gray-300! text-gray-600! transition hover:bg-gray-100 focus:ring-2 focus:ring-offset-2 focus:outline-hidden"
                    @click="closeTopModal()"
                >
                    <span class="sr-only">{{ __('Close modal') }}</span>
                    <svg xmlns="http://www.w3.org/2000/svg" class="h-4 w-4" viewBox="0 0 20 20" fill="currentColor">
                        <path
                            fill-rule="evenodd"
                            d="M4.293 4.293a1 1 0 011.414 0L10 8.586l4.293-4.293a1 1 0 111.414 1.414L11.414 10l4.293 4.293a1 1 0 01-1.414 1.414L10 11.414l-4.293 4.293a1 1 0 01-1.414-1.414L8.586 10 4.293 5.707a1 1 0 010-1.414z"
                            clip-rule="evenodd"
                        />
                    </svg>
                </button>

                <div ref="body" class="p-6 pt-12">
                    <slot />
                </div>
            </div>
        </div>
    </div>
</template>
