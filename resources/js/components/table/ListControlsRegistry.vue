<script setup lang="ts">
import { onMounted, onUpdated, ref } from 'vue'
import NoerdScreen from '../NoerdScreen.vue'
import type { ScreenPayload } from '../../runtime/screen'

/**
 * The registry list actions (ComponentSlotsRegistry LIST_HEADER_ACTIONS, e.g.
 * a module's export button) as nested screens. The wrapper collapses when
 * every action hid itself, so an empty wrapper never carries the parent's gap.
 */
defineProps<{ actions: ScreenPayload[] }>()

const root = ref<HTMLElement | null>(null)
const hasActions = ref(true)

function probe(): void {
    hasActions.value = root.value?.querySelector('button') !== null
}

onMounted(probe)
onUpdated(probe)
</script>

<template>
    <div v-if="actions.length > 0" v-show="hasActions" ref="root" class="flex shrink-0 items-center gap-2">
        <NoerdScreen v-for="action in actions" :key="`list-header-action-${action.name}`" :payload="action" @ready="probe" />
    </div>
</template>
