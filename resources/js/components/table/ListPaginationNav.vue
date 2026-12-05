<script setup lang="ts">
import { ChevronLeftIcon, ChevronRightIcon } from '@heroicons/vue/20/solid'
import { useListContext } from '../list/context'
import type { ListPagination } from '../list/types'
import { __ } from '../../runtime/i18n'

/**
 * Pagination summary ("1-50 of 150") plus icon-only previous/next buttons
 * (table/list-pagination-nav). ONE component for both places it appears — the
 * right group of the filter row and the pagination footer.
 */
defineProps<{ pagination: ListPagination }>()

const { screen } = useListContext()

const buttonClasses =
    'my-auto inline-flex cursor-pointer items-center justify-center gap-2 transition focus:outline-hidden focus:ring-2 focus:ring-offset-2 disabled:opacity-25 rounded-sm h-8 w-8 border border-gray-300 text-gray-700 hover:bg-gray-100 focus:ring-brand-primary/80'
</script>

<template>
    <div class="flex shrink-0 items-center gap-2">
        <span class="hidden whitespace-nowrap text-sm font-normal text-gray-700 tabular-nums sm:inline">
            {{ pagination.summary }}
        </span>
        <button
            type="button"
            :class="buttonClasses"
            :disabled="pagination.onFirstPage || screen.isLoading()"
            :title="__('Previous')"
            :aria-label="__('Previous')"
            @click="screen.call('previousPage', pagination.pageName)"
        >
            <ChevronLeftIcon class="w-4 h-4" aria-hidden="true" />
        </button>
        <button
            type="button"
            :class="buttonClasses"
            :disabled="!pagination.hasMorePages || screen.isLoading()"
            :title="__('Next')"
            :aria-label="__('Next')"
            @click="screen.call('nextPage', pagination.pageName)"
        >
            <ChevronRightIcon class="w-4 h-4" aria-hidden="true" />
        </button>
    </div>
</template>
