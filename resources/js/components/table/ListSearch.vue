<script setup lang="ts">
import { computed, ref } from 'vue'
import TextInput from '../ui/TextInput.vue'
import { useModel } from '../../composables/useModel'
import { useShortcut } from '../../composables/useKeyboard'
import type { ListShortcut } from '../list/types'
import { __ } from '../../runtime/i18n'

/**
 * The list's search field (table/list-search): live, debounced 300 ms, the
 * first element of the filter row. The search-focus shortcut (default `s`)
 * focuses it on the top layer only; Escape leaves the field.
 */
const props = defineProps<{ shortcut: ListShortcut }>()

const search = useModel<string>('search', { live: true, debounce: 300 })
const searchFocused = ref(false)
const input = ref<InstanceType<typeof TextInput> | null>(null)

function element(): HTMLInputElement | null {
    return (input.value?.$el as HTMLInputElement | undefined) ?? null
}

useShortcut(computed(() => props.shortcut.shortcut), () => element()?.focus())

function onEscape(event: KeyboardEvent): void {
    if (searchFocused.value) {
        event.preventDefault()
        event.stopPropagation()
        element()?.blur()
    }
}
</script>

<template>
    <div class="relative w-40 shrink-0 sm:w-56">
        <TextInput
            ref="input"
            v-model="search"
            :placeholder="__('Search')"
            type="text"
            class="mt-0! h-8 w-full pr-8"
            @focus="searchFocused = true"
            @blur="searchFocused = false"
            @keydown.escape="onEscape"
        />
        <!-- The shortcut badge only advertises a keyboard affordance, so it stays on keyboard widths. -->
        <Transition
            enter-active-class="transition ease-out duration-100"
            enter-from-class="opacity-0"
            enter-to-class="opacity-100"
            leave-active-class="transition ease-in duration-75"
            leave-from-class="opacity-100"
            leave-to-class="opacity-0"
        >
            <kbd
                v-show="!searchFocused"
                class="pointer-events-none absolute top-1/2 right-1.5 hidden -translate-y-1/2 rounded border border-gray-300 bg-gray-100 px-1.5 py-0.5 text-xs text-gray-500 lg:block"
                >{{ shortcut.badge }}</kbd
            >
        </Transition>
    </div>
</template>
