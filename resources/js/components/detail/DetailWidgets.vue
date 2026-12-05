<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../../composables/useScreen'
import DetailWidget from './DetailWidget.vue'
import type { EmbeddedScreen } from './types'

/** The widget column of a page (saved records only). */
const props = withDefaults(defineProps<{ widgets?: EmbeddedScreen[] | null }>(), { widgets: null })

const screen = useScreen()
const entries = computed(() => props.widgets ?? ((screen.props.value.widgets ?? []) as EmbeddedScreen[]))
</script>

<template>
    <div v-if="entries.length > 0" class="flex flex-col gap-6">
        <DetailWidget v-for="widget in entries" :key="widget.key" :widget="widget" />
    </div>
</template>
