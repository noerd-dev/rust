<script lang="ts">
import AppLayout from '../layouts/AppLayout.vue'
import AuthLayout from '../layouts/AuthLayout.vue'
import GuestLayout from '../layouts/GuestLayout.vue'

export default {
    layout: (props: Record<string, any>) => {
        switch (props?.screen?.layout) {
            case 'auth':
                return AuthLayout
            case 'guest':
                return GuestLayout
            case 'none':
                return []
            default:
                return AppLayout
        }
    },
}
</script>

<script setup lang="ts">
import { Head, usePage } from '@inertiajs/vue3'
import { computed, onBeforeUnmount, shallowRef, watch } from 'vue'
import { ScreenInstance, type ScreenPayload } from '../runtime/screen'
import ScreenView from '../components/ScreenView.vue'

/**
 * The one Inertia page of noerd: every screen route renders here, the
 * screen's own view comes from the view registry.
 */
const props = defineProps<{ screen: ScreenPayload }>()

const instance = shallowRef<ScreenInstance>(new ScreenInstance(props.screen, { mode: 'page' }))

watch(
    () => props.screen,
    (payload) => {
        if (payload.id === instance.value.id) {
            instance.value.replace(payload)

            return
        }

        instance.value.destroy()
        instance.value = new ScreenInstance(payload, { mode: 'page' })
    },
)

onBeforeUnmount(() => instance.value.destroy())

const page = usePage()

// A screen without a title keeps the application name: an empty <title> would show the bare URL in the browser tab.
const documentTitle = computed(() => instance.value.title.value || (page.props as any)?.noerd?.appName || undefined)
</script>

<template>
    <Head :title="documentTitle" />
    <ScreenView :key="instance.id" :screen="instance" />
</template>
