<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../composables/useScreen'
import { __ } from '../runtime/i18n'
import NoerdScreen from '../components/NoerdScreen.vue'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import AppIcon from '../components/ui/AppIcon.vue'

/** The apps home: module overview slots, the app tiles, the dashboard widgets. */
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
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>{{ __('Home') }}</ModalTitle>
        </template>

        <NoerdScreen v-for="overview in props.overview ?? []" :key="`apps-overview-${overview.name}`" :payload="overview" />

        <div class="mb-12">
            <div class="flex flex-wrap">
                <button
                    v-for="app in apps"
                    :key="`app-${app.id}`"
                    type="button"
                    :disabled="!app.isActive"
                    :class="[
                        'bg-white border border-gray-300 hover:bg-gray-50 w-36 h-36 mr-6 mt-6 flex p-2 py-4 text-sm text-center rounded-lg items-center justify-center',
                        { 'cursor-pointer': app.isActive, 'opacity-50 cursor-not-allowed': !app.isActive },
                    ]"
                    @click="app.isActive && screen.call('openApp', app.name)"
                >
                    <div class="m-auto">
                        <div class="inline-block mb-2">
                            <AppIcon v-if="app.icon" :icon="app.icon" :class="props.selectedApp === app.name ? 'stroke-brand-primary' : 'stroke-black'" />
                        </div>

                        <div :class="['text-gray-500 w-full', { 'text-gray-400': !app.isActive }]">
                            {{ app.title }}
                        </div>

                        <div v-if="!app.isActive" class="text-xs text-gray-400 mt-1">
                            {{ __('Inactive') }}
                        </div>
                    </div>
                </button>
            </div>
        </div>

        <NoerdScreen v-if="props.dashboardWidgets" :payload="props.dashboardWidgets" />
    </DetailPage>
</template>
