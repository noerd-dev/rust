<script setup lang="ts">
import { computed } from 'vue'

/**
 * The one pill of the framework. `variant` colours it
 * (neutral by default, primary, success, warning, danger), `size` xs is the
 * widget-list size.
 */
const props = withDefaults(defineProps<{ variant?: string; size?: string }>(), { variant: 'neutral', size: 'sm' })

const variantClasses = computed(
    () =>
        ({
            primary: 'bg-brand-primary/10 text-brand-primary',
            success: 'bg-green-100 text-green-800',
            warning: 'bg-yellow-100 text-yellow-800',
            danger: 'bg-red-100 text-red-800',
        })[props.variant] ?? 'bg-gray-100 text-gray-700',
)
</script>

<template>
    <span
        :class="[
            'inline-flex items-center rounded-full px-2 py-0.5 font-medium whitespace-nowrap',
            variantClasses,
            size === 'xs' ? 'text-[11px]' : 'text-xs leading-tight',
        ]"
        ><slot
    /></span>
</template>
