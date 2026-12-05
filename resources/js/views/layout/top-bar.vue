<script setup lang="ts">
import { computed } from 'vue'
import { Link } from '@inertiajs/vue3'
import { Cog6ToothIcon } from '@heroicons/vue/24/outline'
import { useScreen } from '../../composables/useScreen'
import { shell, shellOffset } from '../../composables/useShell'
import { __ } from '../../runtime/i18n'
import NoerdScreen from '../../components/NoerdScreen.vue'
import ActionMenu from '../../components/ui/ActionMenu.vue'
import ActionMenuItem from '../../components/ui/ActionMenuItem.vue'

/**
 * The top bar: the navigation toggle, the quick menu,
 * module slots, the setup link and the profile menu.
 */
const screen = useScreen()
const props = computed(() => screen.props.value)

const style = computed(() => {
    const offset = shellOffset(!!props.value.hasNavigation)

    return offset ? `left: ${offset}; width: calc(100% - ${offset})` : ''
})

// Toggles ONLY the navigation; the app bar is toggled at the bottom of the
// navigation. On mobile the toggle is transient (no session).
function toggleNavigation(): void {
    if (props.value.hasNavigation) {
        shell.showSidebar = !shell.showSidebar
        if (shell.isDesktop) {
            shell.desktopSidebar = shell.showSidebar
            void screen.call('setSidebarVisibility', shell.showSidebar)
        }

        return
    }

    // No navigation: the button is the only way to reach the app bar.
    if (!shell.isDesktop) {
        shell.showSidebar = !shell.showSidebar
        shell.showAppbar = shell.showSidebar
    } else {
        shell.showAppbar = !shell.showAppbar
        shell.desktopAppbar = shell.showAppbar
        void screen.call('setAppbarVisibility', shell.showAppbar)
    }
}
</script>

<template>
    <div
        :style="style"
        class="fixed top-[calc(var(--banner-height,0px)_+_var(--impersonation-banner-height,0px)_+_var(--environment-banner-height,0px))] left-0 w-full bg-white z-40"
    >
        <div>
            <div class="flex py-2 gap-x-4 px-6 w-full">
                <div class="flex border-gray-300 w-full py-1">
                    <button type="button" :aria-label="__('Toggle navigation')" class="my-auto mr-6 shrink-0 text-gray-600 hover:text-gray-500" @click="toggleNavigation">
                        <svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" aria-hidden="true">
                            <g fill="currentColor" stroke-linecap="square" stroke-linejoin="miter" stroke-miterlimit="10">
                                <rect x="2" y="4" width="20" height="16" rx="2" ry="2" fill="none" stroke="currentColor" stroke-width="2"></rect>
                                <line x1="6" y1="16" x2="6" y2="8" fill="none" stroke="currentColor" stroke-width="2"></line>
                            </g>
                        </svg>
                    </button>

                    <NoerdScreen v-if="props.quickMenu" :payload="props.quickMenu" />

                    <!-- pl-4 matches gap-x-4 so the gap between the scrolling quick menu and the first
                         icon equals the spacing between the icons themselves -->
                    <div class="ml-auto my-auto flex items-center gap-x-4 pl-4 shrink-0">
                        <NoerdScreen v-for="slot in props.slots ?? []" :key="slot.name" :payload="slot" />

                        <!-- A link, not a button inside a link: one focus stop, one role. -->
                        <Link
                            v-if="props.isAdmin"
                            :href="props.setupUrl"
                            :aria-label="__('View setup')"
                            :title="__('View setup')"
                            class="focus:ring-brand-primary/80 my-auto inline-flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-sm text-gray-700 transition hover:bg-gray-100 focus:ring-2 focus:ring-offset-2 focus:outline-hidden"
                        >
                            <Cog6ToothIcon class="h-5 w-5" aria-hidden="true" />
                        </Link>

                        <!-- Profile dropdown -->
                        <ActionMenu width="w-48" wrapper-class="relative shrink-0" :label="__('Open user menu')">
                            <template #trigger="{ open, toggle }">
                                <button
                                    id="user-menu-button"
                                    type="button"
                                    class="relative flex rounded-full bg-white focus:outline-hidden focus:ring-2 focus:ring-brand-border focus:ring-offset-2"
                                    :aria-expanded="open"
                                    aria-haspopup="true"
                                    @click="toggle"
                                >
                                    <span class="absolute -inset-1.5"></span>
                                    <span class="sr-only">{{ __('Open user menu') }}</span>
                                    <div class="rounded-full text-xs bg-brand-primary/10 text-brand-primary w-7 h-7 leading-7 text-center">
                                        {{ props.initials }}
                                    </div>
                                </button>
                            </template>

                            <!-- The profile is the person's own account — closed while impersonating. -->
                            <ActionMenuItem v-if="props.showProfile" :href="props.profileUrl" navigate>
                                {{ __('Profile') }}
                            </ActionMenuItem>

                            <ActionMenuItem @click="screen.call('logout')">
                                {{ __('Sign Out') }}
                            </ActionMenuItem>
                        </ActionMenu>
                    </div>
                </div>
            </div>
        </div>
    </div>
</template>
