<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { setRootCssVar, shell } from '../../composables/useShell'
import { __ } from '../../runtime/i18n'
import NoerdScreen from '../../components/NoerdScreen.vue'
import Button from '../../components/ui/Button.vue'
import Icon from '../../components/ui/Icon.vue'

/**
 * The sidebar: the app bar column, the navigation column
 * with the app bar toggle and the drag-resizable width (200–500px, persisted
 * to the session via saveSidebarWidth), the mobile overlay.
 */
const MIN = 200
const MAX = 500
const STEP = 16

const screen = useScreen()
const props = computed(() => screen.props.value)

// noerdSidebarResize: the width lives in --sidebar-nav-width while dragging
// and is persisted on release; the handle is operable from the keyboard too.
const width = ref(MIN)
let resizing = false
let startX = 0
let startWidth = 0

function currentWidth(): number {
    return parseInt(getComputedStyle(document.documentElement).getPropertyValue('--sidebar-nav-width'), 10) || MIN
}

function applyWidth(value: number): void {
    width.value = Math.max(MIN, Math.min(MAX, Math.round(value)))
    setRootCssVar('--sidebar-nav-width', `${width.value}px`)
}

function persist(): void {
    void screen.call('saveSidebarWidth', `${currentWidth()}px`)
}

function start(event: MouseEvent): void {
    resizing = true
    startX = event.clientX
    startWidth = currentWidth()
    event.preventDefault()
}

function move(event: MouseEvent): void {
    if (resizing) {
        applyWidth(startWidth + (event.clientX - startX))
    }
}

function stop(): void {
    if (!resizing) {
        return
    }
    resizing = false
    persist()
}

function nudge(direction: number): void {
    applyWidth(currentWidth() + direction * STEP)
    persist()
}

function toggleAppbar(): void {
    shell.showAppbar = !shell.showAppbar
    // Persists on desktop only — on mobile the app bar is transient.
    if (shell.isDesktop) {
        shell.desktopAppbar = shell.showAppbar
        void screen.call('toggleAppbar')
    }
}

onMounted(() => {
    width.value = currentWidth()
    window.addEventListener('mousemove', move)
    window.addEventListener('mouseup', stop)
})

onBeforeUnmount(() => {
    window.removeEventListener('mousemove', move)
    window.removeEventListener('mouseup', stop)
})
</script>

<template>
    <div>
        <!-- Mobile overlay background (below lg only) -->
        <Transition enter-active-class="transition-opacity" enter-from-class="opacity-0" leave-active-class="transition-opacity" leave-to-class="opacity-0">
            <div v-show="shell.showSidebar" class="lg:hidden fixed inset-0 z-50 bg-gray-900/80" @click="shell.showSidebar = false"></div>
        </Transition>

        <!-- Mobile close button (below lg only) -->
        <Transition enter-active-class="transition" enter-from-class="opacity-0 scale-90" leave-active-class="transition" leave-to-class="opacity-0 scale-90">
            <div v-show="shell.showSidebar" class="lg:hidden fixed top-4 right-4 z-50">
                <Button variant="icon" icon="x-mark" type="button" class="bg-black/50! text-white!" @click="shell.showSidebar = false">
                    <span class="sr-only">{{ __('Close sidebar') }}</span>
                </Button>
            </div>
        </Transition>

        <!-- Sidebar -->
        <div class="flex">
            <!-- First column sidebar / Apps -->
            <NoerdScreen v-if="props.appBar" :payload="props.appBar" />

            <!-- Second column sidebar / Navigation -->
            <div
                v-if="props.hasNavigation"
                v-show="shell.showSidebar"
                class="fixed top-0 lg:top-[calc(var(--banner-height,0px)_+_var(--impersonation-banner-height,0px)_+_var(--environment-banner-height,0px))] bottom-0 z-50 lg:z-40 bg-brand-navi flex flex-col border-r border-gray-300"
                :style="`width: var(--sidebar-nav-width); margin-left: ${shell.showAppbar ? 'var(--sidebar-apps-width)' : '0'}`"
            >
                <NoerdScreen v-if="props.navigation" :payload="props.navigation" />

                <!-- Toggle Appbar Button -->
                <div class="border-gray-200 border-t mt-auto flex items-center">
                    <!-- Home shortcut — only visible while the app bar is hidden -->
                    <Transition enter-active-class="transition-opacity" enter-from-class="opacity-0" leave-active-class="transition-opacity" leave-to-class="opacity-0">
                        <button v-show="!shell.showAppbar" type="button" class="p-3 text-gray-400 hover:text-gray-600 transition-colors" @click="screen.call('openHome')">
                            <span class="sr-only">{{ __('Home') }}</span>
                            <Icon name="home" class="w-5 h-5" />
                        </button>
                    </Transition>

                    <button type="button" :aria-label="__('Toggle app bar')" class="p-3 text-gray-400 hover:text-gray-600 transition-colors" @click="toggleAppbar">
                        <Icon name="chevron-left" :class="['w-5 h-5 transition-transform duration-200', shell.showAppbar ? '' : 'rotate-180']" />
                    </button>
                </div>
                <!-- Resize Handle -->
                <div
                    role="separator"
                    aria-orientation="vertical"
                    :aria-label="__('Resize navigation')"
                    aria-valuemin="200"
                    aria-valuemax="500"
                    :aria-valuenow="width"
                    tabindex="0"
                    class="absolute right-0 top-0 h-full w-0.5 cursor-col-resize hover:bg-brand-primary/40 transition-all focus:bg-brand-primary/40 focus:outline-none"
                    @mousedown="start"
                    @keydown.left.prevent="nudge(-1)"
                    @keydown.right.prevent="nudge(1)"
                ></div>
            </div>
        </div>
    </div>
</template>
