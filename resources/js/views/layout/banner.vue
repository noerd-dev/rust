<script setup lang="ts">
import { computed, watchEffect } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { setRootCssVar } from '../../composables/useShell'
import { __ } from '../../runtime/i18n'
import NoerdScreen from '../../components/NoerdScreen.vue'

/** The configured announcement banner (app-configs/banner.yml), dismissible per session. */
const styles: Record<string, string> = {
    warning: 'bg-yellow-500 text-yellow-900',
    danger: 'bg-red-600 text-white',
    info: 'bg-blue-500 text-white',
    success: 'bg-green-500 text-white',
}

const screen = useScreen()
const active = computed(() => screen.props.value.activeBanner ?? null)
const bgClass = computed(() => styles[active.value?.type ?? 'warning'] ?? styles.warning)

watchEffect(() => setRootCssVar('--banner-height', active.value ? '36px' : '0px'))
</script>

<template>
    <div>
        <div v-if="active" :class="['fixed top-[calc(var(--environment-banner-height,0px)+var(--impersonation-banner-height,0px))] left-0 w-full z-50', bgClass]">
            <div class="px-4 py-2 text-center text-sm font-medium flex items-center justify-center relative">
                <div class="flex-1 text-center">
                    <NoerdScreen v-if="active.component" :payload="active.component" />
                    <template v-else>{{ active.message }}</template>
                </div>

                <button v-if="active.dismissible" type="button" class="absolute right-4 p-1 hover:opacity-70 transition-opacity" @click="screen.call('dismiss', active.index)">
                    <span class="sr-only">{{ __('Dismiss') }}</span>
                    <svg class="h-4 w-4" fill="none" viewBox="0 0 24 24" stroke-width="2" stroke="currentColor">
                        <path stroke-linecap="round" stroke-linejoin="round" d="M6 18L18 6M6 6l12 12" />
                    </svg>
                </button>
            </div>
        </div>
    </div>
</template>
