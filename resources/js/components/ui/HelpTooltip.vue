<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from 'vue'
import { onClickOutside } from '../../composables/onClickOutside'
import Icon from './Icon.vue'

/**
 * The question mark next to a field label. The panel is
 * teleported to <body> because detail modals apply persistent transforms and
 * compact labels use `truncate` — both would clip an in-place panel.
 */
const props = withDefaults(defineProps<{ text?: string | null; icon?: string; iconClass?: string }>(), {
    text: null,
    icon: 'question-mark-circle',
    iconClass: 'text-gray-400 hover:text-gray-600',
})

const helpText = computed(() => String(props.text ?? '').trim())
const open = ref(false)
const trigger = ref<HTMLElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const position = ref({ top: 0, left: 0 })

onClickOutside(trigger, () => (open.value = false))

// x-anchor.top.offset.6: centered above the trigger, 6px gap, kept in the viewport.
async function place(): Promise<void> {
    await nextTick()
    if (!trigger.value || !panel.value) {
        return
    }
    const rect = trigger.value.getBoundingClientRect()
    const width = panel.value.offsetWidth
    const height = panel.value.offsetHeight
    const left = Math.min(Math.max(4, rect.left + rect.width / 2 - width / 2), window.innerWidth - width - 4)
    const top = rect.top - height - 6

    position.value = { top: top < 4 ? rect.bottom + 6 : top, left }
}

function show(): void {
    open.value = true
    void place()
}

function toggle(): void {
    open.value ? (open.value = false) : show()
}

function onEscape(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
        open.value = false
    }
}

onMounted(() => window.addEventListener('keydown', onEscape))
onBeforeUnmount(() => window.removeEventListener('keydown', onEscape))
</script>

<template>
    <span v-if="helpText !== ''" class="inline-flex align-middle">
        <!-- type=button + prevent/stop: the icon sits inside <label for="…">, so a
             forwarded click would activate the control (and toggle a checkbox). -->
        <button
            ref="trigger"
            type="button"
            :aria-expanded="open"
            :class="[
                'focus-visible:ring-brand-border ms-1 inline-flex shrink-0 cursor-help rounded-full align-middle focus:outline-none focus-visible:ring-2',
                iconClass,
            ]"
            @mouseenter="show"
            @mouseleave="open = false"
            @focus="show"
            @blur="open = false"
            @click.prevent.stop="toggle"
        >
            <Icon :name="icon" class="size-4" />
            <span class="sr-only">{{ helpText }}</span>
        </button>

        <Teleport to="body">
            <Transition
                enter-active-class="transition-opacity duration-100"
                enter-from-class="opacity-0"
                leave-active-class="transition-opacity duration-100"
                leave-to-class="opacity-0"
            >
                <div
                    v-show="open"
                    ref="panel"
                    role="tooltip"
                    aria-hidden="true"
                    :style="{ position: 'fixed', top: `${position.top}px`, left: `${position.left}px` }"
                    class="z-[100] max-w-xs rounded-md bg-gray-900 px-2.5 py-1.5 text-xs leading-snug font-normal whitespace-normal text-white shadow-lg"
                >
                    {{ helpText }}
                </div>
            </Transition>
        </Teleport>
    </span>
</template>
