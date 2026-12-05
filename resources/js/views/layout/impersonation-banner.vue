<script setup lang="ts">
import { onMounted } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { setRootCssVar } from '../../composables/useShell'
import { __ } from '../../runtime/i18n'

/** "You are logged in as …" while impersonating, with the way back. */
const screen = useScreen()

onMounted(() => setRootCssVar('--impersonation-banner-height', screen.state.isImpersonating ? '36px' : '0px'))
</script>

<template>
    <div>
        <div v-if="screen.state.isImpersonating" class="fixed top-[var(--environment-banner-height,0px)] left-0 w-full z-50 bg-yellow-500 text-yellow-900">
            <div class="px-4 py-2 text-center text-sm font-medium flex items-center justify-center relative">
                <div class="flex-1 text-center">
                    {{ __('You are logged in as :name', { name: screen.state.userName }) }}
                </div>

                <button
                    type="button"
                    class="absolute right-4 px-3 py-0.5 text-xs font-semibold bg-yellow-900 text-yellow-100 rounded hover:bg-yellow-800 transition-colors"
                    @click="screen.call('stopImpersonating')"
                >
                    {{ __('Return to your account') }}
                </button>
            </div>
        </div>
    </div>
</template>
