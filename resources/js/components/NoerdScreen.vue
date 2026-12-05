<script setup lang="ts">
import { onBeforeUnmount, shallowRef, watch } from 'vue'
import { frameUrl, loadScreen, ScreenInstance, type ScreenPayload } from '../runtime/screen'
import ScreenView from './ScreenView.vue'

/**
 * A screen inside the page (a frame): an embedded detail, a quick-menu
 * button, a relation field, a modal's content. It renders the payload the
 * parent already received (a nested screen the server rendered with it) or
 * loads the screen by name from its frame URL.
 */
const props = withDefaults(
    defineProps<{
        name?: string
        params?: Record<string, unknown>
        payload?: ScreenPayload | null
        syncUrl?: boolean
    }>(),
    { params: () => ({}), payload: null, syncUrl: false },
)

const emit = defineEmits<{ ready: [screen: ScreenInstance]; failed: [error: unknown] }>()

const instance = shallowRef<ScreenInstance | null>(null)
let unmounted = false
// The mount the parent last rendered this screen with (ScreenPayload.mount).
let mounted: string | null = null

function adopt(payload: ScreenPayload): void {
    // The parent rendered again and mounted the same child with the same
    // arguments: the living screen owns its state (what the person typed
    // since), as a Livewire child keeps its own across its parent's renders.
    // Only other arguments (another record) or another screen replace it.
    if (instance.value && payload.mount !== undefined && payload.mount === mounted) {
        return
    }

    mounted = payload.mount ?? null

    if (instance.value && instance.value.id === payload.id) {
        instance.value.replace(payload)

        return
    }

    instance.value?.destroy()
    instance.value = new ScreenInstance(payload, { syncUrl: props.syncUrl, mode: 'frame' })
    emit('ready', instance.value)
}

async function mount(): Promise<void> {
    if (!props.name) {
        return
    }

    try {
        const payload = await loadScreen(frameUrl(props.name, props.params))

        // Closed while loading (a modal dismissed at once): an instance created
        // now would stay registered on the event bus for good.
        if (!unmounted) {
            adopt(payload)
        }
    } catch (error) {
        if (!unmounted) {
            emit('failed', error)
        }
    }
}

watch(
    () => props.payload,
    (payload) => {
        if (payload) {
            adopt(payload)
        } else if (!instance.value) {
            void mount()
        }
    },
    { immediate: true },
)

onBeforeUnmount(() => {
    unmounted = true
    instance.value?.destroy()
})

defineExpose({ instance })
</script>

<template>
    <!-- Keyed: ScreenView provides its screen once, so a new instance needs a new ScreenView. -->
    <ScreenView v-if="instance" :key="instance.id" :screen="instance" />
    <slot v-else name="loading" />
</template>
