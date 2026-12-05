<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch, nextTick } from 'vue'
import ActionMenu from '../ui/ActionMenu.vue'
import ActionMenuItem from '../ui/ActionMenuItem.vue'
import Title from '../ui/Title.vue'
import ListControlsPrimary from './ListControlsPrimary.vue'
import ListControlsRegistry from './ListControlsRegistry.vue'
import ListControlsSecondary from './ListControlsSecondary.vue'
import ListFilters from './ListFilters.vue'
import ListPaginationNav from './ListPaginationNav.vue'
import ListSearch from './ListSearch.vue'
import { useListContext } from '../list/context'
import type { ListHeaderData, ListPagination } from '../list/types'
import { __ } from '../../runtime/i18n'

/**
 * The generic list header (table/list-header + modal-title): TWO rows at every
 * viewport width.
 *
 * • The TITLE row: the title with its record count (and the view switcher when
 *   the list ships several YAML views) on the left, every button on the right.
 * • The FILTER row, only when something belongs in it: the search field, the
 *   filters in a horizontally SCROLLING strip and on the right the registry
 *   list actions followed by the pagination summary.
 *
 * Neither row ever wraps and nothing collapses into a drawer.
 */
const props = defineProps<{
    title: string
    header: ListHeaderData
    pagination: ListPagination | null
    /** The list is the outermost page of a modal: the title names the dialog. */
    isModal: boolean
    modalTitleId: string | null
    modalControlsClass: string
}>()

const { screen } = useListContext()

// noerdScrollShadow: hide the idle scrollbar thumb while nothing overflows.
const strip = ref<HTMLElement | null>(null)
let observer: ResizeObserver | null = null

function syncScrollbar(): void {
    const element = strip.value
    if (element) {
        element.classList.toggle('noerd-scrollbar-idle', element.scrollWidth <= element.clientWidth)
    }
}

function observe(): void {
    observer?.disconnect()
    observer = null
    if (!strip.value || typeof ResizeObserver === 'undefined') {
        return
    }
    syncScrollbar()
    observer = new ResizeObserver(syncScrollbar)
    observer.observe(strip.value)
    Array.from(strip.value.children).forEach((child) => observer?.observe(child))
}

onMounted(observe)
watch(
    () => [props.header.filters.length, props.header.chips.length, props.header.hasFilters],
    () => void nextTick(observe),
)
onBeforeUnmount(() => observer?.disconnect())
</script>

<template>
    <div>
        <div class="border-b border-gray-300 px-6 py-6">
            <Title row>
                <span class="contents">
                    <div class="flex w-full min-w-0 items-center">
                        <!-- The title never clips its own overflow: the view switcher's dropdown is an absolutely positioned child. -->
                        <div class="min-w-0">
                            <ActionMenu v-if="header.views.length > 1" align="left" width="w-56" wrapper-class="relative min-w-0">
                                <template #trigger="{ open, toggle }">
                                    <button
                                        type="button"
                                        class="flex min-w-0 max-w-full cursor-pointer items-center gap-1 rounded focus:outline-hidden"
                                        :aria-expanded="open"
                                        aria-haspopup="true"
                                        :title="__('Switch list view')"
                                        @click="toggle"
                                    >
                                        <span :id="isModal && modalTitleId ? modalTitleId : undefined" class="truncate">{{ title }}</span>
                                        <span v-if="header.totalFormatted !== null" class="shrink-0 font-light">({{ header.totalFormatted }})</span>
                                        <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" stroke-width="1.5" stroke="currentColor" class="w-4 h-4 my-auto shrink-0 text-gray-500">
                                            <path stroke-linecap="round" stroke-linejoin="round" d="m19.5 8.25-7.5 7.5-7.5-7.5" />
                                        </svg>
                                    </button>
                                </template>

                                <ActionMenuItem v-for="view in header.views" :key="view.key" :active="view.active" @click="screen.call('switchListView', view.key)">
                                    {{ view.title }}
                                    <span class="opacity-50">({{ view.appLabel }})</span>
                                </ActionMenuItem>
                            </ActionMenu>
                            <div v-else :id="isModal && modalTitleId ? modalTitleId : undefined" class="truncate">
                                {{ title }}
                                <span v-if="header.totalFormatted !== null" class="font-light"> ({{ header.totalFormatted }}) </span>
                            </div>
                        </div>

                        <div :class="['ml-auto flex shrink-0 items-center gap-2 pl-4', isModal ? modalControlsClass : '']">
                            <ListControlsSecondary :csv="header.csv" :actions="header.secondary" />
                            <ListControlsPrimary :actions="header.primary" />
                        </div>
                    </div>
                </span>
            </Title>
        </div>

        <div v-if="header.hasFilterRow" class="flex w-full min-w-0 items-center gap-x-2 border-b border-gray-300 px-6 py-2 text-sm font-normal">
            <div v-if="header.search" class="shrink-0">
                <ListSearch :shortcut="header.search" />
            </div>

            <!-- overflow-x-scroll keeps the 6px track reserved and -mb-[6px] cancels it out of the layout;
                 p-1 opens room on every side for the controls' focus rings. -->
            <div
                v-if="header.hasFilters"
                ref="strip"
                class="noerd-scrollbar noerd-scrollbar-idle -mb-[6px] flex min-w-0 flex-1 items-center gap-x-2 overflow-x-scroll p-1"
            >
                <ListFilters :filters="header.filters" :chips="header.chips" :has-clear-all="header.hasClearAll" />
            </div>

            <div class="ml-auto flex shrink-0 items-center gap-2 pl-2">
                <ListControlsRegistry :actions="header.registry" />
                <ListPaginationNav v-if="pagination && pagination.total > 0" :pagination="pagination" />
            </div>
        </div>
    </div>
</template>
