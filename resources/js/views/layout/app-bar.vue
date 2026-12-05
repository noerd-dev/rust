<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { shell } from '../../composables/useShell'
import Icon from '../../components/ui/Icon.vue'
import AppIcon from '../../components/ui/AppIcon.vue'

/**
 * The apps column: home, the tenant's apps, the version.
 */
interface App {
    id: number
    name: string
    title: string
    icon: string | null
    isActive: boolean
}

const screen = useScreen()
const props = computed(() => screen.props.value)
const apps = computed<App[]>(() => props.value.apps ?? [])
const isHome = computed(() => props.value.selectedApp === props.value.homeApp)
</script>

<template>
    <div>
        <Transition
            v-if="props.authenticated"
            enter-active-class="transition ease-out duration-150"
            enter-from-class="opacity-0 scale-90"
            enter-to-class="opacity-100 scale-100"
            leave-active-class="transition ease-in duration-150"
            leave-from-class="opacity-100 scale-100"
            leave-to-class="opacity-0 scale-90"
        >
            <div
                v-show="shell.showAppbar && (shell.isDesktop || shell.showSidebar)"
                class="bg-brand-navi border-r pt-[8px] border-gray-300 my-0 transition-[width] fixed top-0 lg:top-[calc(var(--banner-height,0px)_+_var(--impersonation-banner-height,0px)_+_var(--environment-banner-height,0px))] bottom-0 z-50 lg:z-40 flex flex-col"
                style="width: var(--sidebar-apps-width)"
            >
                <div class="text-xs text-center overflow-y-auto flex-1 pb-6">
                    <!-- Home -->
                    <button type="button" class="cursor-pointer w-full" @click="screen.call('openHome')">
                        <div :class="[{ 'bg-brand-primary/5! border-brand-primary!': isHome }, 'hover:bg-brand-navi-hover flex mt-2 h-[40px] w-[40px] rounded-full mx-auto']">
                            <div class="my-auto flex-1">
                                <Icon name="home" :class="['mx-auto w-5 h-5', isHome ? 'text-gray-900' : 'text-gray-600']" />
                            </div>
                        </div>
                    </button>
                    <div class="border-b border-gray-300 mx-4 mt-3 mb-1"></div>

                    <button
                        v-for="app in apps"
                        :key="`app-${app.id}`"
                        type="button"
                        :disabled="!app.isActive"
                        :class="app.isActive ? 'cursor-pointer w-full' : 'opacity-50 w-full'"
                        @click="app.isActive && screen.call('openApp', app.name)"
                    >
                        <div
                            :class="[
                                { 'bg-brand-primary/5!  border-brand-primary!': props.selectedApp === app.name },
                                'hover:bg-brand-navi-hover flex mt-4 h-[45px] w-[45px] rounded-sm  mx-auto',
                            ]"
                        >
                            <AppIcon
                                v-if="app.icon"
                                :icon="app.icon"
                                :class="[
                                    props.selectedApp === app.name ? 'stroke-black border-brand-primary' : 'stroke-black border-transparent hover:border-gray-500!',
                                    'border-l-2',
                                ]"
                            />
                        </div>
                        <div class="text-gray-900 text-[11px] mt-1">{{ app.title }}</div>
                    </button>
                </div>

                <div v-if="props.appVersion" class="shrink-0 truncate px-1 py-2 text-center text-[10px] text-gray-500" :title="props.appVersion">
                    {{ props.appVersion }}
                </div>
            </div>
        </Transition>
    </div>
</template>
