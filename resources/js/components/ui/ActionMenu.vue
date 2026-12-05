<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, provide, ref, watch } from 'vue'
import { __ } from '../../runtime/i18n'
import { onClickOutside } from '../../composables/onClickOutside'
import { ACTION_MENU_KEY } from './context'

/**
 * The dropdown primitive (trigger + role="menu" panel).
 * The `trigger` slot replaces the default kebab button and receives
 * `{ open, toggle, close }`. Keyboard (noerdActionMenu): opening focuses the
 * first entry (or a `[data-noerd-action-menu-autofocus]` field), arrows /
 * Home / End move, Escape closes and returns the focus to the trigger.
 *
 * `anchor` positions the panel fixed below the wrapper (bottom-end), for
 * menus inside a scrolling or overflow-hidden container.
 */
const props = withDefaults(
    defineProps<{
        align?: 'left' | 'right' | string
        width?: string
        label?: string | null
        anchor?: boolean | string | HTMLElement | null
        wrapperClass?: string
        panelClass?: string | null
    }>(),
    { align: 'right', width: 'w-56', label: null, anchor: null, wrapperClass: 'relative inline-block text-left', panelClass: null },
)

const open = ref(false)
const root = ref<HTMLElement | null>(null)
const panel = ref<HTMLElement | null>(null)
const anchorStyle = ref<Record<string, string>>({})
let returnFocus: HTMLElement | null = null

function close(): void {
    open.value = false
}

function toggle(): void {
    open.value = !open.value
}

provide(ACTION_MENU_KEY, { open, close })
onClickOutside(root, close)

const panelClasses = computed(() => {
    let classes = `z-90 rounded-md bg-white py-1 shadow-lg ring-1 ring-black/5 focus:outline-hidden ${props.width}`
    if (!props.anchor) {
        classes += ` absolute mt-2 ${props.align === 'left' ? 'left-0 origin-top-left' : 'right-0 origin-top-right'}`
    }
    if (props.panelClass) {
        classes += ` ${props.panelClass}`
    }

    return classes
})

function anchorElement(): HTMLElement | null {
    if (props.anchor instanceof HTMLElement) {
        return props.anchor
    }
    if (typeof props.anchor === 'string' && props.anchor !== '') {
        return (root.value?.querySelector(props.anchor) as HTMLElement | null) ?? root.value
    }

    return root.value
}

function placeAnchored(): void {
    if (!props.anchor || !panel.value) {
        return
    }
    const rect = anchorElement()?.getBoundingClientRect()
    if (!rect) {
        return
    }
    const width = panel.value.offsetWidth
    anchorStyle.value = {
        position: 'fixed',
        top: `${rect.bottom}px`,
        left: `${Math.max(4, rect.right - width)}px`,
    }
}

function items(): HTMLElement[] {
    if (!root.value) {
        return []
    }

    return Array.from(root.value.querySelectorAll<HTMLElement>('[role="menuitem"]')).filter(
        (item) => item.closest('[data-noerd-action-menu]') === root.value && !(item as HTMLButtonElement).disabled && item.offsetParent !== null,
    )
}

function focusItem(index: number): void {
    const list = items()
    if (list.length === 0) {
        return
    }
    list[(index + list.length) % list.length].focus()
}

watch(open, async (value) => {
    if (value) {
        const active = document.activeElement as HTMLElement | null
        returnFocus = active && root.value?.contains(active) ? active : null
        await nextTick()
        placeAnchored()
        const autofocus = root.value?.querySelector<HTMLElement>('[data-noerd-action-menu-autofocus]')
        if (autofocus && autofocus.offsetParent !== null) {
            autofocus.focus()

            return
        }
        focusItem(0)

        return
    }

    const target = returnFocus
    returnFocus = null
    // Only take the focus back when it is still inside the menu — a click elsewhere keeps what the reader clicked.
    if (target && (root.value?.contains(document.activeElement) || document.activeElement === document.body)) {
        target.focus?.()
    }
})

function onKeydown(event: KeyboardEvent): void {
    const target = event.target as HTMLElement

    if (event.key === 'Escape') {
        if (open.value) {
            event.preventDefault()
            event.stopPropagation()
            open.value = false
        }

        return
    }

    if (!open.value) {
        if (['ArrowDown', 'ArrowUp'].includes(event.key) && target.closest('[role="menu"]') === null) {
            event.preventDefault()
            open.value = true
        }

        return
    }

    const list = items()
    const current = list.indexOf(document.activeElement as HTMLElement)

    switch (event.key) {
        case 'ArrowDown':
            event.preventDefault()
            focusItem(current + 1)
            break
        case 'ArrowUp':
            event.preventDefault()
            focusItem(current === -1 ? -1 : current - 1)
            break
        case 'Home':
            event.preventDefault()
            focusItem(0)
            break
        case 'End':
            event.preventDefault()
            focusItem(-1)
            break
        case 'Tab':
            open.value = false
            break
    }
}

function onViewportChange(): void {
    if (open.value) {
        placeAnchored()
    }
}

window.addEventListener('resize', onViewportChange)
window.addEventListener('scroll', onViewportChange, true)
onBeforeUnmount(() => {
    window.removeEventListener('resize', onViewportChange)
    window.removeEventListener('scroll', onViewportChange, true)
})

defineExpose({ open, toggle, close })
</script>

<template>
    <div ref="root" data-noerd-action-menu :class="wrapperClass" @keydown="onKeydown">
        <slot name="trigger" :open="open" :toggle="toggle" :close="close">
            <button
                type="button"
                :aria-expanded="open"
                aria-haspopup="true"
                class="inline-flex cursor-pointer items-center justify-center rounded-md bg-white px-2.5 py-1.5 text-sm font-semibold text-gray-900 shadow-xs ring-1 ring-gray-300 ring-inset hover:bg-gray-50"
                @click="toggle"
            >
                <span class="sr-only">{{ label ?? __('Actions') }}</span>
                <svg class="h-5 w-5" xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor">
                    <path
                        stroke-linecap="round"
                        stroke-linejoin="round"
                        d="M4.5 12a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0Zm9 0a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0Zm9 0a1.5 1.5 0 1 1-3 0 1.5 1.5 0 0 1 3 0Z"
                    />
                </svg>
            </button>
        </slot>

        <Transition
            enter-active-class="transition ease-out duration-150"
            enter-from-class="opacity-0 scale-90"
            enter-to-class="opacity-100 scale-100"
            leave-active-class="transition ease-in duration-150"
            leave-from-class="opacity-100 scale-100"
            leave-to-class="opacity-0 scale-90"
        >
            <div v-show="open" ref="panel" role="menu" aria-orientation="vertical" tabindex="-1" :class="panelClasses" :style="anchorStyle">
                <slot :open="open" :close="close" />
            </div>
        </Transition>
    </div>
</template>
