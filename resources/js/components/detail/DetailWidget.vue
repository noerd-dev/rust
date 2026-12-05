<script setup lang="ts">
import NoerdScreen from '../NoerdScreen.vue'
import type { EmbeddedScreen } from './types'

/**
 * A bordered card with an embedded list in minimal
 * mode (its "Show more" link re-opens the full list).
 */
defineProps<{ widget: EmbeddedScreen }>()
</script>

<template>
    <div class="overflow-hidden rounded-lg border border-gray-200 bg-white [--noerd-page-inset:0px]">
        <div v-if="widget.title" class="border-b border-gray-200 px-4 py-2 text-sm font-semibold text-gray-700">{{ widget.title }}</div>
        <NoerdScreen :key="widget.key" :name="widget.component" :params="widget.params" />
    </div>
</template>
