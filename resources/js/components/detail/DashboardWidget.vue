<script setup lang="ts">
import { useSlots } from 'vue'

/** A bordered panel with a title row (or a `header` slot) and a scrolling body. */
withDefaults(defineProps<{ title?: string | null; count?: string | number | null }>(), { title: null, count: null })

const slots = useSlots()
</script>

<template>
    <div class="flex h-full flex-col overflow-hidden rounded-lg border border-gray-300 bg-white">
        <div v-if="slots.header || title !== null" class="shrink-0 border-b border-gray-200 px-4 py-3 text-sm">
            <slot name="header">
                <div class="flex items-center justify-between">
                    <div class="font-medium text-gray-700">{{ title }}</div>
                    <div v-if="count !== null" class="font-semibold">{{ count }}</div>
                </div>
            </slot>
        </div>

        <div class="min-h-0 flex-1 overflow-y-auto"><slot /></div>
    </div>
</template>
