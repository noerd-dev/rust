<script setup lang="ts">
import { computed, onBeforeUnmount, watch } from 'vue'
import { useOptionalScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'

/**
 * The transient "saved" feedback. Shown while the
 * screen's boolean `property` is true; resets it (deferred write) after 3 s.
 */
const props = withDefaults(defineProps<{ message?: string | null; property?: string }>(), { message: null, property: 'showSuccessIndicator' })

const screen = useOptionalScreen()
const visible = computed(() => !!screen?.get(props.property))
let timer: ReturnType<typeof setTimeout> | undefined

watch(
    visible,
    (value) => {
        clearTimeout(timer)
        if (value && screen) {
            timer = setTimeout(() => screen.set(props.property, false), 3000)
        }
    },
    { immediate: true },
)

onBeforeUnmount(() => clearTimeout(timer))
</script>

<template>
    <Transition leave-active-class="transition-opacity duration-1000" leave-to-class="opacity-0">
        <div v-show="visible" class="flex">
            <div class="ml-auto flex">
                <div class="shrink-0">
                    <svg class="h-5 w-5 text-green-400" viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
                        <path
                            fill-rule="evenodd"
                            d="M10 18a8 8 0 100-16 8 8 0 000 16zm3.857-9.809a.75.75 0 00-1.214-.882l-3.483 4.79-1.88-1.88a.75.75 0 10-1.06 1.061l2.5 2.5a.75.75 0 001.137-.089l4-5.5z"
                            clip-rule="evenodd"
                        />
                    </svg>
                </div>
                <div class="ml-3">
                    <p class="text-sm font-medium text-green-800">{{ message || __('Successfully saved') }}</p>
                </div>
            </div>
        </div>
    </Transition>
</template>
