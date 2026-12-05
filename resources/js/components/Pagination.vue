<script setup lang="ts">
import { computed } from 'vue'
import ListPaginationNav from './table/ListPaginationNav.vue'
import { useListContext } from './list/context'
import type { ListPagination } from './list/types'
import { __ } from '../runtime/i18n'

/**
 * The list's pagination footer (noerd::pagination): the rows-per-page select
 * and the same summary + previous/next buttons the filter row shows at the
 * top. The options never exceed NoerdList::MAX_PER_PAGE.
 */
const props = defineProps<{ pagination: ListPagination }>()

const { screen } = useListContext()

const perPage = computed({
    get: () => String(screen.state.perPage ?? props.pagination.perPage),
    set: (value: string) => void screen.set('perPage', Number(value), { live: true }),
})
</script>

<template>
    <div>
        <nav role="navigation" :aria-label="__('Pagination Navigation')" class="flex items-center justify-between py-3">
            <label class="flex items-center gap-2 text-sm text-gray-700">
                <span class="whitespace-nowrap">{{ __('Rows per page') }}</span>
                <select
                    v-model="perPage"
                    class="focus:border-brand-primary focus:ring-brand-primary h-8 cursor-pointer rounded-md border-gray-300 py-1 pr-7 pl-2 text-sm text-gray-700"
                >
                    <option v-for="size in pagination.perPageOptions" :key="size" :value="String(size)">{{ size }}</option>
                </select>
            </label>

            <div class="ml-auto">
                <ListPaginationNav :pagination="pagination" />
            </div>
        </nav>
    </div>
</template>
