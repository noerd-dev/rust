<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { useScreen } from '../../composables/useScreen'
import { shell } from '../../composables/useShell'
import { __ } from '../../runtime/i18n'
import Icon from '../../components/ui/Icon.vue'
import NavigationElement from '../../components/layout/NavigationElement.vue'
import NavigationButton from '../../components/layout/NavigationButton.vue'
import type { NavigationEntry } from '../../components/layout/navigation'

/**
 * The block menus of the sidebar: collapsible
 * blocks (open state in $expanded, persisted by openStatus) and
 * sub-navigations that cross-fade in place of the navigation.
 */
interface Block {
    key: string | number
    title: string
    rawTitle: string
    heroicon: string | null
    style: 'list' | 'buttons'
    isSubmenu: boolean
    entries: NavigationEntry[]
    entry: NavigationEntry | null
}

const screen = useScreen()
const root = ref<HTMLElement | null>(null)
const blocks = computed<Block[]>(() => screen.state.blocks ?? [])
const submenu = ref<string | number | null>(screen.state.openSubmenu ?? null)
const triggers = new Map<string | number, HTMLElement>()
const backButtons = new Map<string | number, HTMLElement>()

function enterSubmenu(key: string | number): void {
    submenu.value = key
    if (root.value) {
        root.value.scrollTop = 0
    }
    void nextTick(() => backButtons.get(key)?.focus())
}

function leaveSubmenu(): void {
    const key = submenu.value
    submenu.value = null
    void nextTick(() => (key !== null ? triggers.get(key)?.focus() : undefined))
}

function isExpanded(block: Block): boolean {
    return !!screen.state.expanded?.[block.key]
}

function toggleBlock(block: Block): void {
    screen.set(`expanded.${block.key}`, !isExpanded(block))
    void screen.call('openStatus', block.rawTitle)
}
</script>

<template>
    <div
        ref="root"
        :class="shell.showSidebar ? 'pl-6 pr-5' : 'pl-3 pr-3'"
        style="scrollbar-gutter: stable"
        class="noerd-scrollbar flex grow flex-col gap-y-3 pt-6 overflow-y-auto overflow-x-hidden pb-4 border-gray-300"
    >
        <!-- The navigation and every sub-navigation share one grid cell, so the panel
             that leaves and the one that enters cross-fade in place. -->
        <div class="grid">
            <!-- The navigation -->
            <Transition
                enter-active-class="transition ease-out duration-200"
                enter-from-class="opacity-0 -translate-x-3"
                enter-to-class="opacity-100 translate-x-0"
                leave-active-class="transition ease-in duration-150"
                leave-from-class="opacity-100 translate-x-0"
                leave-to-class="opacity-0 -translate-x-3"
            >
                <div v-show="submenu === null" class="[grid-area:1/1] min-w-0">
                    <template v-for="block in blocks" :key="block.key">
                        <!-- A sub-navigation: one entry that opens the block's entries -->
                        <ul v-if="block.isSubmenu" role="list" class="pb-2">
                            <li :class="['flex group hover:bg-brand-navi-hover rounded-lg pr-1', { 'bg-brand-primary/5': block.key === screen.state.openSubmenu }]">
                                <button
                                    :ref="(el) => el && triggers.set(block.key, el as HTMLElement)"
                                    type="button"
                                    :aria-expanded="submenu === block.key ? 'true' : 'false'"
                                    class="flex flex-1 cursor-pointer items-center border-l-2 border-transparent -ml-6 pl-9 group-hover:border-gray-500 gap-x-1 text-gray-900 p-1.5 px-1 text-left text-sm"
                                    @click="enterSubmenu(block.key)"
                                >
                                    <Icon v-if="block.heroicon" :name="block.heroicon" class="w-4 h-4 mr-2 text-gray-800" />
                                    <span v-show="shell.showSidebar">{{ block.title }}</span>
                                    <Icon v-show="shell.showSidebar" name="chevron-right" class="ml-auto w-4 h-4 shrink-0 text-gray-500" />
                                </button>
                            </li>
                        </ul>
                        <div v-else-if="block.entries.length > 0">
                            <button type="button" class="hover:text-black w-full py-2" @click="toggleBlock(block)">
                                <div class="font-bold text-xs flex">
                                    <div v-show="shell.showSidebar" class="font-semibold text-gray-600">
                                        {{ block.title }}
                                    </div>
                                    <div v-show="isExpanded(block) && shell.showSidebar" class="ml-auto">
                                        <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="w-4 h-4">
                                            <path stroke-linecap="round" stroke-linejoin="round" d="M6 18 18 6M6 6l12 12" />
                                        </svg>
                                    </div>
                                    <div v-show="!isExpanded(block) && shell.showSidebar" class="ml-auto">
                                        <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="w-4 h-4">
                                            <path stroke-linecap="round" stroke-linejoin="round" d="m19.5 8.25-7.5 7.5-7.5-7.5" />
                                        </svg>
                                    </div>
                                </div>
                            </button>
                            <div v-show="isExpanded(block) || !shell.showSidebar" class="pt-2 pb-2">
                                <div v-if="block.style === 'buttons'" class="flex flex-col gap-2">
                                    <NavigationButton v-for="entry in block.entries" :key="`btn-${entry.title}`" :entry="entry" />
                                </div>
                                <ul v-else role="list" class="space-y-1">
                                    <NavigationElement v-for="entry in block.entries" :key="`nav-${entry.key}`" :entry="entry" />
                                </ul>
                            </div>
                        </div>
                        <ul v-if="block.entry" role="list" class="pb-2">
                            <NavigationElement :entry="block.entry" />
                        </ul>
                    </template>
                </div>
            </Transition>

            <!-- One panel per sub-navigation -->
            <template v-for="block in blocks" :key="`submenu-${block.key}`">
                <Transition
                    v-if="block.isSubmenu"
                    enter-active-class="transition ease-out duration-200"
                    enter-from-class="opacity-0 translate-x-3"
                    enter-to-class="opacity-100 translate-x-0"
                    leave-active-class="transition ease-in duration-150"
                    leave-from-class="opacity-100 translate-x-0"
                    leave-to-class="opacity-0 translate-x-3"
                >
                    <div v-show="submenu === block.key" class="[grid-area:1/1] min-w-0">
                        <button
                            :ref="(el) => el && backButtons.set(block.key, el as HTMLElement)"
                            type="button"
                            class="flex w-full cursor-pointer items-center gap-x-1 py-2 text-xs font-semibold text-gray-600 hover:text-black"
                            @click="leaveSubmenu"
                        >
                            <Icon name="chevron-left" class="w-4 h-4 shrink-0" />
                            <span v-show="shell.showSidebar">{{ __('Back') }}</span>
                        </button>
                        <div v-show="shell.showSidebar" class="flex items-center gap-x-2 pt-3 pb-1 text-sm font-semibold text-gray-900">
                            <Icon v-if="block.heroicon" :name="block.heroicon" class="w-4 h-4 text-gray-800" />
                            {{ block.title }}
                        </div>
                        <div class="pt-2 pb-2">
                            <div v-if="block.style === 'buttons'" class="flex flex-col gap-2">
                                <NavigationButton v-for="entry in block.entries" :key="`sub-${block.key}-btn-${entry.title}`" :entry="entry" />
                            </div>
                            <ul v-else role="list" class="space-y-1">
                                <NavigationElement v-for="entry in block.entries" :key="`sub-${block.key}-nav-${entry.key}`" :entry="entry" />
                            </ul>
                        </div>
                    </div>
                </Transition>
            </template>
        </div>
    </div>
</template>
