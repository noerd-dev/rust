<script setup lang="ts">
/** The flashed `status` of the auth screens. */
defineProps<{ status?: string | null }>()
</script>

<template>
    <div v-if="status" class="text-sm font-medium text-green-600">{{ status }}</div>
</template>
