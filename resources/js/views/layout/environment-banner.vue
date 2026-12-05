<script setup lang="ts">
import { onMounted } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { setRootCssVar } from '../../composables/useShell'

/** The environment banner (local / development / staging) on top of every page. */
const screen = useScreen()

onMounted(() => setRootCssVar('--environment-banner-height', screen.state.environment ? '36px' : '0px'))
</script>

<template>
    <div>
        <div v-if="screen.state.environment" :class="['fixed top-0 left-0 w-full z-50', screen.state.bgClass]">
            <div class="px-4 py-2 text-center text-sm font-semibold tracking-wide">
                {{ screen.state.label }}
            </div>
        </div>
    </div>
</template>
