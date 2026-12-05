<script setup lang="ts">
import { usePositionTheme, type PositionTheme } from './types'
import { computed } from 'vue'

/** One cell of a position row; the padding follows the theme. */
const props = withDefaults(defineProps<{ theme?: Partial<PositionTheme> | null; width?: string }>(), { theme: null, width: 'w-32' })

const hostTheme = usePositionTheme(() => props.theme)
const resolved = computed(() => hostTheme())
</script>

<template>
    <td :class="`${width} ${resolved.cellClasses}`.trim()"><slot /></td>
</template>
