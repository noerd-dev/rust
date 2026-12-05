<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted } from 'vue'
import { router, usePage } from '@inertiajs/vue3'
import { ModalStack } from '@noerd/modal-vue'
import NoerdScreen from '../components/NoerdScreen.vue'
import ModalContent from '../components/ModalContent.vue'
import ScreenErrorNotice from '../components/ScreenErrorNotice.vue'
import { closeMobileNavigation, handleResize, seedShell, setRootCssVar, shellOffset } from '../composables/useShell'
import { restoreFlashedModal } from '../runtime/modal-host'

/**
 * The application layout: the modal stack, the banners, the main column
 * padded by the sidebar, the sidebar and the top bar. The shell screens are
 * shared props (HandleNoerdInertiaRequests), mounted on the server for every
 * visit; the shell UI state (useShell) lives across visits.
 */
const page = usePage<any>()
const noerd = computed(() => page.props.noerd ?? {})
const shellProps = computed(() => noerd.value.shell ?? {})

seedShell(shellProps.value)

const mainStyle = computed(() => {
    const offset = shellOffset(!!shellProps.value.hasNavigation)

    return offset ? `padding-left: ${offset}` : ''
})

let stopNavigateListener: (() => void) | null = null

onMounted(() => {
    window.addEventListener('resize', handleResize)
    handleResize()
    // The stored width (ShellState) is the root style's start value; keep it in sync.
    if (shellProps.value.navigationWidth) {
        setRootCssVar('--sidebar-nav-width', shellProps.value.navigationWidth)
    }
    // On mobile the navigation is transient: hidden after every page change.
    stopNavigateListener = router.on('navigate', () => closeMobileNavigation())
    restoreFlashedModal(noerd.value.modal?.open ?? null, !!noerd.value.modal?.fullscreen)
})

onBeforeUnmount(() => {
    window.removeEventListener('resize', handleResize)
    stopNavigateListener?.()
})
</script>

<template>
    <div>
        <ModalStack :content="ModalContent" />
        <ScreenErrorNotice />

        <NoerdScreen v-if="shellProps.environmentBanner" :payload="shellProps.environmentBanner" />
        <template v-if="noerd.authenticated">
            <NoerdScreen v-if="shellProps.impersonationBanner" :payload="shellProps.impersonationBanner" />
            <NoerdScreen v-if="shellProps.banner" :payload="shellProps.banner" />
        </template>

        <div class="h-dvh">
            <main class="h-full" :style="mainStyle">
                <div
                    class="min-h-full bg-white"
                    :class="
                        noerd.authenticated
                            ? 'pt-[calc(2.9375rem+var(--banner-height,0px)+var(--impersonation-banner-height,0px)+var(--environment-banner-height,0px))]'
                            : 'pt-[var(--environment-banner-height,0px)]'
                    "
                >
                    <slot />
                </div>
            </main>

            <NoerdScreen v-if="shellProps.sidebar" :payload="shellProps.sidebar" />
            <NoerdScreen v-if="noerd.authenticated && shellProps.topBar" :payload="shellProps.topBar" />
        </div>
    </div>
</template>
