<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useModalContext } from '@noerd/modal-vue'
import ListGrid from './ListGrid.vue'
import ListHeader from '../table/ListHeader.vue'
import ListMinimal from './ListMinimal.vue'
import ListSelectionBar from './ListSelectionBar.vue'
import ListTable from './ListTable.vue'
import ObjectAccessDenied from './ObjectAccessDenied.vue'
import Pagination from '../Pagination.vue'
import { createListContext } from './context'
import { useListKeyboard } from '../../composables/useKeyboard'
import { useScreen } from '../../composables/useScreen'
import type { ListRow, ListData } from './types'

/**
 * A YAML-driven list inside its page chrome, for every NoerdList screen. The header (title
 * row + filter row) sits above the scrolling body, the selection bar in the
 * footer. The default slot renders above the list inside the body (a notice
 * of the hosting screen); `showList: false` renders the chrome with the slot
 * only. The `footer` slot fills the footer when the selection bar does not
 * (a page's own save bar).
 *
 * Keyboard: ↑/↓ move the highlighted row, Enter opens it — only for the list
 * that owns the keys (the last one mounted or hovered) on the top layer.
 */
const props = withDefaults(defineProps<{ showList?: boolean; hideHead?: boolean }>(), { showList: true, hideHead: false })

const screen = useScreen()
const { list, callRow } = createListContext(screen)
const modalContext = useModalContext()

const root = ref<HTMLElement | null>(null)
const isNestedPage = ref(false)

onMounted(() => {
    // A page nested in another page (a full list inside a detail tab) takes neither
    // the modal chrome nor the viewport height.
    isNestedPage.value = !!root.value?.parentElement?.closest('[data-noerd-page]')
})

const data = computed<ListData>(() => list.value)
const isModal = computed(() => !!modalContext && !isNestedPage.value)
const showHeader = computed(() => props.showList && !props.hideHead && !data.value.compact && !!data.value.header && data.value.mode !== 'minimal')

const rootClass = computed(() => {
    const classes = ['flex flex-col']

    if (data.value.disableModal) {
        classes.push('-mx-(--noerd-page-inset)')

        return classes
    }

    if (isModal.value && modalContext) {
        classes.push(
            '-m-6 -mt-12 flex flex-col max-h-[calc(100dvh-64px)] transition-[min-height,max-height] duration-200 ease-out ' +
                (modalContext.isRight
                    ? 'sm:max-h-[calc(100dvh)]'
                    : modalContext.modalFullscreen.value
                      ? 'sm:min-h-[100dvh] sm:max-h-[100dvh]'
                      : 'sm:min-h-0 sm:max-h-[calc(100dvh-7rem)]'),
        )
    } else if (!isNestedPage.value) {
        classes.push('h-[calc(100dvh_-_2.9375rem_-_var(--banner-height,0px)_-_var(--impersonation-banner-height,0px)_-_var(--environment-banner-height,0px))]')
    }

    return classes
})

const rows = computed(() => (data.value.mode === 'table' || data.value.mode === 'grid' ? ((data.value.rows ?? []) as ListRow[]) : []))

const { selectedRow, claim } = useListKeyboard({
    listId: computed(() => data.value.listId),
    rowCount: () => rows.value.length,
    onEnter: (position) => {
        const row = rows.value[position]
        if (row) {
            callRow('openListRow', row.id)
        }
    },
})

const selectedCount = computed(() => ((screen.state.selectedRecordIds ?? []) as unknown[]).length)
const footerMode = computed<'picker' | 'bulk' | null>(() => {
    if (!props.showList || data.value.objectAccessDenied || !data.value.multiSelect) {
        return null
    }
    if (data.value.returnsSelection) {
        return 'picker'
    }

    return (data.value.bulkActions ?? []).length > 0 && selectedCount.value > 0 ? 'bulk' : null
})

const showPagination = computed(() => !data.value.compact && !!data.value.pagination && rows.value.length > 0)
</script>

<template>
    <div ref="root" data-noerd-page :class="rootClass">
        <ListHeader
            v-if="showHeader && data.header"
            :title="data.title ?? ''"
            :header="data.header"
            :pagination="data.pagination ?? null"
            :is-modal="isModal"
            :modal-title-id="modalContext?.modalTitleId ?? null"
            :modal-controls-class="modalContext?.modalControlsClass ?? ''"
        />

        <!-- The body publishes its px-6 as --noerd-page-inset, so a disableModal page nested
             inside it breaks out by exactly this padding. -->
        <div class="flex-1 min-h-0 px-6 [--noerd-page-inset:1.5rem] overflow-y-auto">
            <slot />

            <template v-if="showList">
                <ListMinimal v-if="data.mode === 'minimal'" />
                <div v-else>
                    <ObjectAccessDenied v-if="data.objectAccessDenied" />
                    <div v-else :data-row-count="rows.length" @mouseenter="claim">
                        <div v-if="!hideHead && !data.compact" :class="{ '-mx-6 border-b border-gray-300 px-6': !!data.description }">
                            <div v-if="data.description" class="w-full py-6 pr-36 text-sm text-gray-700">{{ data.description }}</div>
                        </div>

                        <ListGrid v-if="data.mode === 'grid'" :selected-row="selectedRow" @select="selectedRow = $event" />
                        <ListTable v-else :selected-row="selectedRow" @select="selectedRow = $event" />

                        <div v-if="showPagination && data.pagination">
                            <Pagination :pagination="data.pagination" />
                        </div>
                    </div>
                </div>
            </template>
        </div>

        <div v-if="footerMode" class="z-50 flex w-full border-t border-gray-300 px-8 py-4 pb-[max(1rem,env(safe-area-inset-bottom))]">
            <ListSelectionBar :mode="footerMode" />
        </div>
        <div v-else-if="$slots.footer" class="z-50 flex w-full border-t border-gray-300 px-8 py-4 pb-[max(1rem,env(safe-area-inset-bottom))]">
            <slot name="footer" />
        </div>
    </div>
</template>
