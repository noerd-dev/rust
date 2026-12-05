<script setup lang="ts">
import { computed } from 'vue'
import Button from '../ui/Button.vue'
import { useShortcut } from '../../composables/useKeyboard'
import { useListContext } from '../list/context'
import type { ListHeaderAction } from '../list/types'

/**
 * One YAML header action of a list (list-controls-primary / -secondary): a
 * modal (modalRoute: with modalComponent: as fallback, or modalComponent:
 * alone) or a method of the list screen (action:). The first action of the
 * YAML carries the new-entry shortcut unless it names its own; the shortcut
 * fires on the top layer only.
 */
const props = defineProps<{ action: ListHeaderAction; variant: 'primary' | 'secondary' }>()

const { run } = useListContext()

const icon = computed(() => props.action.heroicon ?? (props.variant === 'primary' ? 'plus' : null))

function trigger(): void {
    run(props.action.target)
}

useShortcut(computed(() => props.action.shortcut?.shortcut ?? null), trigger)
</script>

<template>
    <div :class="variant === 'secondary' ? 'shrink-0' : undefined">
        <Button :variant="variant" :icon="icon" class="relative h-8 whitespace-nowrap" @click.prevent="trigger">
            {{ action.label }}
            <!-- Hidden on touch widths: the badge only advertises a keyboard shortcut. -->
            <template v-if="action.shortcut">
                <kbd
                    v-if="variant === 'primary'"
                    class="ml-2 hidden rounded border border-white/30 bg-white/20 px-1 py-0.5 text-xs text-brand-primary-text lg:inline-block"
                    >{{ action.shortcut.badge }}</kbd
                >
                <kbd v-else class="ml-2 hidden rounded border border-gray-300 bg-gray-100 px-1 py-0.5 text-xs text-gray-500 lg:inline-block">{{ action.shortcut.badge }}</kbd>
            </template>
        </Button>
    </div>
</template>
