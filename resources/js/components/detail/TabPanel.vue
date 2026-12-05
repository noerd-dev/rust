<script setup lang="ts">
import { computed } from 'vue'
import { standalonePageChrome, usePageChrome } from '../../composables/usePageChrome'

/**
 * Hidden panels keep their layout space (visibility
 * instead of display), each panel scrolls on its own. `show` hides the panel
 * on top of the tab switch (a showIf of the tab).
 */
const props = withDefaults(defineProps<{ number: number; show?: boolean }>(), { show: true })

const page = usePageChrome() ?? standalonePageChrome()
const active = computed(() => Number(page.currentTab.value) === props.number)
</script>

<template>
    <div
        v-show="show"
        :data-noerd-tab-panel="number"
        class="-mx-6 -mb-8 min-h-0 overflow-y-auto px-6 pb-8"
        :class="active ? 'visible' : 'invisible pointer-events-none'"
    >
        <slot />
    </div>
</template>
