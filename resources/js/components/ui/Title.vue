<script setup lang="ts">
/**
 * `row` keeps the header on ONE non-wrapping row at every
 * breakpoint (the generic list header); detail headers stay stacked below `lg`.
 */
withDefaults(defineProps<{ row?: boolean }>(), { row: false })
</script>

<template>
    <div
        :class="[
            'mx-auto my-auto w-full items-center font-semibold text-slate-900',
            { 'lg:flex lg:h-[30px]': !row, 'flex h-[30px]': row },
        ]"
    >
        <slot />
    </div>
</template>
