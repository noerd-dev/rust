<script setup lang="ts">
import { computed } from 'vue'
import { provideScreen } from '../composables/useScreen'
import { views } from '../runtime/registry'
import type { ScreenInstance } from '../runtime/screen'

const props = defineProps<{ screen: ScreenInstance }>()

provideScreen(props.screen)

const view = computed(() => views.get(props.screen.view.value))
</script>

<template>
    <component :is="view" v-if="view" :key="screen.id" />
    <div v-else class="m-4 rounded-md border border-red-200 bg-red-50 p-4 text-sm text-red-700">
        No view is registered for <code>{{ screen.view.value }}</code> (screen <code>{{ screen.name }}</code>).
    </div>
</template>
