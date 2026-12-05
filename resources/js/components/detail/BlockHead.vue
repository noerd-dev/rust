<script setup lang="ts">
import { computed, onMounted, onUpdated, ref, useSlots } from 'vue'
import NoerdScreen from '../NoerdScreen.vue'
import type { ScreenPayload } from '../../runtime/screen'

/**
 * The title/description of a form block
 * and its action row (the component's own `blockActions`, then the
 * module-contributed detail header actions). The row collapses when every
 * action hid itself.
 */
const props = withDefaults(
    defineProps<{
        title?: string | null
        description?: string | null
        headerActions?: ScreenPayload[]
    }>(),
    { title: null, description: null, headerActions: () => [] },
)

const slots = useSlots()
const actionsEl = ref<HTMLElement | null>(null)
const hasActions = ref(false)
const showRow = computed(() => !!slots.blockActions || props.headerActions.length > 0)

function measure(): void {
    hasActions.value = !!actionsEl.value?.querySelector('button, a')
}

onMounted(measure)
onUpdated(measure)
</script>

<template>
    <div class="flex items-start justify-between gap-4">
        <div class="min-w-0">
            <div v-if="title" class="pb-2 text-sm leading-6 font-semibold text-gray-900">{{ title }}</div>
            <p v-if="description" class="mt-1 text-sm text-gray-500">{{ description }}</p>
        </div>
        <div v-if="showRow" v-show="hasActions" ref="actionsEl" class="flex shrink-0 items-center gap-2 pt-1">
            <slot name="blockActions" />
            <NoerdScreen v-for="action in headerActions" :key="action.mount ?? action.id" :payload="action" />
        </div>
    </div>
</template>
