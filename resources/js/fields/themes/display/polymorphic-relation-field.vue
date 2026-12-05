<script setup lang="ts">
import { useRelationField } from '../../../composables/useRelationField'

/** The polymorphic relation field of the display theme: a relation as text — nothing to pick or clear. */
const { state, label } = useRelationField()
</script>

<template>
    <div class="flex gap-2 text-sm">
        <div class="w-28 shrink-0 truncate text-gray-500" :title="label">{{ label }}</div>
        <div class="min-w-0 truncate text-gray-900">{{ state.displayTitle }}</div>
    </div>
</template>
