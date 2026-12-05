<script setup lang="ts">
/**
 * A card of settings rows — every toggle inside is one
 * padded row, separated by hairlines. An optional title and description head it.
 */
withDefaults(defineProps<{ title?: string | null; description?: string | null }>(), { title: null, description: null })
</script>

<template>
    <section>
        <div v-if="title !== null || description !== null" class="mb-3 px-1">
            <h3 v-if="title !== null" class="text-sm font-semibold text-gray-900">{{ title }}</h3>
            <p v-if="description !== null" class="mt-0.5 text-[13px] leading-5 text-gray-500">{{ description }}</p>
        </div>

        <!-- The rows are the direct children: padded and hovered here, so a toggle needs no context. -->
        <div
            class="divide-y divide-gray-100 overflow-hidden rounded-xl bg-white shadow-xs ring-1 ring-gray-900/[0.07] *:px-4 *:py-4 *:transition-colors sm:*:px-5 *:hover:bg-gray-50/70 *:has-disabled:hover:bg-transparent"
        >
            <slot />
        </div>
    </section>
</template>
