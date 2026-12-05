<script setup lang="ts">
import NoerdScreen from '../NoerdScreen.vue'
import BlockHead from './BlockHead.vue'
import type { EmbeddedScreen } from './types'

/**
 * A list embedded below the form in its compact,
 * full-width variant, mounted on demand.
 */
defineProps<{ list: EmbeddedScreen }>()
</script>

<template>
    <div class="my-6">
        <BlockHead v-if="list.title" :title="list.title" :description="list.description ?? null" />
        <NoerdScreen :key="list.key" :name="list.component" :params="list.params" />
    </div>
</template>
