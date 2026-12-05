<script setup lang="ts">
import { ref } from 'vue'
import ActionMenu from '../ui/ActionMenu.vue'
import Icon from '../ui/Icon.vue'
import { useListContext } from '../list/context'
import type { RowActionData } from '../list/types'
import { __ } from '../../runtime/i18n'

/**
 * The kebab menu of a row (`actions:` of the `action` column): a modal for the
 * row record (route with the component as fallback) or a method of the list
 * screen, optionally behind a confirmation. The trigger shows on row hover,
 * while the menu is open and whenever the keyboard focus is inside it.
 */
defineProps<{ actions: RowActionData[]; rowId: string }>()

const { run, list } = useListContext()
const menu = ref<InstanceType<typeof ActionMenu> | null>(null)

function select(action: RowActionData, close: () => void): void {
    close()

    if (action.target.kind === 'method' && action.confirm && !window.confirm(action.confirm)) {
        return
    }

    run(action.target)
}

</script>

<template>
    <ActionMenu
        ref="menu"
        wrapper-class="relative ml-auto inline-block text-left opacity-0 group-hover:opacity-100 focus-within:opacity-100"
        :class="menu?.open ? 'opacity-100' : ''"
        @click.stop
    >
        <template #trigger="{ open, toggle }">
            <button
                :id="`row-menu-button-${list.listId || 'list'}-${rowId}`"
                type="button"
                class="focus:ring-brand-border inline-flex h-full w-full justify-center rounded-md bg-white px-3 py-1 text-xs font-semibold text-gray-900 shadow-xs ring-1 ring-gray-300 ring-inset hover:bg-gray-50 focus:ring-2 focus:outline-hidden"
                :aria-expanded="open ? 'true' : 'false'"
                aria-haspopup="true"
                :aria-label="__('Actions')"
                @click="toggle"
            >
                <svg class="my-auto text-zinc-600" xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
                    <g fill="currentColor">
                        <circle cx="8" cy="8" r="2"></circle>
                        <circle cx="2" cy="8" r="2"></circle>
                        <circle cx="14" cy="8" r="2"></circle>
                    </g>
                </svg>
            </button>
        </template>

        <template #default="{ close }">
            <button
                v-for="(action, index) in actions"
                :key="`row-action-${rowId}-${index}`"
                type="button"
                class="group flex w-full cursor-pointer items-center px-4 py-2 text-left text-sm text-gray-700 hover:bg-gray-50 focus:bg-gray-50 focus:outline-hidden"
                role="menuitem"
                tabindex="-1"
                @click.prevent="select(action, close)"
            >
                <Icon v-if="action.heroicon" :name="action.heroicon" class="mr-2 h-4 w-4 text-gray-800" />
                {{ action.label }}
            </button>
        </template>
    </ActionMenu>
</template>
