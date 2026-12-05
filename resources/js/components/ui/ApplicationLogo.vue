<script setup lang="ts">
import { computed } from 'vue'
import { usePage } from '@inertiajs/vue3'

/** Config('noerd.branding.logo'), shared as noerd.branding.logo. */
const page = usePage<any>()
const logo = computed<string | null>(() => page.props.noerd?.branding?.logo ?? null)
const appName = computed<string>(() => page.props.noerd?.appName ?? '')
</script>

<template>
    <img v-if="logo" :src="logo" :alt="appName" />
</template>
