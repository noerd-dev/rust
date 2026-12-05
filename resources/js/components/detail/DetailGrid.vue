<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../../composables/useScreen'
import DetailWidgets from './DetailWidgets.vue'
import type { EmbeddedScreen } from './types'

/**
 * The page body next to the widget column — two thirds
 * content, one third widgets, once the record is saved and has widgets.
 */
const props = withDefaults(defineProps<{ widgets?: EmbeddedScreen[] | null }>(), { widgets: null })

const screen = useScreen()
const entries = computed(() => props.widgets ?? ((screen.props.value.widgets ?? []) as EmbeddedScreen[]))
</script>

<template>
    <div v-if="entries.length > 0" class="grid grid-cols-1 gap-6 lg:grid-cols-3">
        <div class="min-w-0 lg:col-span-2"><slot /></div>
        <aside class="min-w-0 lg:col-span-1">
            <DetailWidgets :widgets="entries" />
        </aside>
    </div>
    <slot v-else />
</template>
