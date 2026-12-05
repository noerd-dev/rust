<script setup lang="ts">
import { computed } from 'vue'
import { __ } from '../../../runtime/i18n'
import BlockHead from '../BlockHead.vue'
import { usePositionTheme, type PositionTheme } from './types'

/** Card of a position block — block head plus a themed body. */
const props = withDefaults(defineProps<{ theme?: Partial<PositionTheme> | null; title?: string; description?: string }>(), {
    theme: null,
    title: 'Positions',
    description: '',
})

const hostTheme = usePositionTheme(() => props.theme)
const resolved = computed(() => hostTheme())
</script>

<template>
    <div class="mt-6 rounded-lg bg-white shadow-xs">
        <BlockHead :title="title === '' ? '' : __(title)" :description="description === '' ? '' : __(description)" />
        <div :class="resolved.sectionPadding"><slot /></div>
    </div>
</template>
