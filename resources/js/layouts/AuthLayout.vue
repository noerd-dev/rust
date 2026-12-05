<script setup lang="ts">
import { computed } from 'vue'
import { usePage } from '@inertiajs/vue3'
import NoerdScreen from '../components/NoerdScreen.vue'
import ScreenErrorNotice from '../components/ScreenErrorNotice.vue'

/**
 * The auth layout: a white page under the environment banner.
 */
const page = usePage<any>()
const shell = computed(() => page.props.noerd?.shell ?? {})
</script>

<template>
    <div class="min-h-screen bg-white pt-[var(--environment-banner-height,0px)]">
        <NoerdScreen v-if="shell.environmentBanner" :payload="shell.environmentBanner" />
        <slot />
        <ScreenErrorNotice />
    </div>
</template>
