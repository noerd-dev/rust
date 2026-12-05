<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue'
import { bus } from '../../runtime/bus'
import { useOptionalScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'

/**
 * "Saved." for two seconds after the surrounding
 * screen dispatched the event `on`, fading out.
 */
const props = defineProps<{ on: string }>()

const screen = useOptionalScreen()
const shown = ref(false)
let timeout: ReturnType<typeof setTimeout> | undefined

const off = bus.on(props.on, (_params, event) => {
    if (screen && event.sourceId && event.sourceId !== screen.id) {
        return
    }
    clearTimeout(timeout)
    shown.value = true
    timeout = setTimeout(() => (shown.value = false), 2000)
})

onBeforeUnmount(() => {
    off()
    clearTimeout(timeout)
})
</script>

<template>
    <Transition leave-active-class="transition-opacity duration-[1500ms]" leave-to-class="opacity-0">
        <div v-show="shown" class="text-sm text-gray-600">
            <slot>{{ __('Saved.') }}</slot>
        </div>
    </Transition>
</template>
