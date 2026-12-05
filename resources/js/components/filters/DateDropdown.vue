<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { ChevronDownIcon, ChevronRightIcon } from '@heroicons/vue/20/solid'
import { onClickOutside } from '../../composables/onClickOutside'
import { useListContext } from '../list/context'
import type { HeaderFilterData } from '../list/types'
import { __ } from '../../runtime/i18n'

/**
 * A date header filter (filters/date-dropdown): the relative periods plus a
 * picked date. The panels are fixed-positioned so they escape the horizontally
 * scrolling filter strip. "Select date" opens the picker on click and from the
 * keyboard (Enter/Space, Arrow Right); Escape closes it and returns the focus.
 */
const props = withDefaults(defineProps<{ filter: HeaderFilterData; full?: boolean }>(), { full: false })

const { screen } = useListContext()

const open = ref(false)
const showDatePicker = ref(false)
const customDate = ref(props.filter.isCustomDate ? props.filter.value : '')
const root = ref<HTMLElement | null>(null)

// A changed filter (applied, cleared through a chip) restarts the picked date.
watch(
    () => [props.filter.value, props.filter.isCustomDate] as const,
    ([value, isCustomDate]) => {
        customDate.value = isCustomDate ? value : ''
    },
)

const trigger = ref<HTMLElement | null>(null)
const dateButton = ref<HTMLElement | null>(null)
const dateInput = ref<HTMLInputElement | null>(null)
const mainPanel = ref<HTMLElement | null>(null)
const datePanel = ref<HTMLElement | null>(null)
const mainStyle = ref<Record<string, string>>({})
const dateStyle = ref<Record<string, string>>({})

onClickOutside(
    root,
    () => {
        open.value = false
        showDatePicker.value = false
    },
    [mainPanel, datePanel],
)

function place(): void {
    const rect = trigger.value?.getBoundingClientRect()
    if (rect) {
        mainStyle.value = { position: 'fixed', top: `${rect.bottom + 4}px`, left: `${rect.left}px` }
    }
    const dateRect = dateButton.value?.getBoundingClientRect()
    if (dateRect) {
        dateStyle.value = { position: 'fixed', top: `${dateRect.top}px`, left: `${dateRect.right}px` }
    }
}

watch([open, showDatePicker], async () => {
    await nextTick()
    place()
})

function onViewportChange(): void {
    if (open.value) {
        place()
    }
}
window.addEventListener('resize', onViewportChange)
window.addEventListener('scroll', onViewportChange, true)
onBeforeUnmount(() => {
    window.removeEventListener('resize', onViewportChange)
    window.removeEventListener('scroll', onViewportChange, true)
})

function onEscape(event: KeyboardEvent): void {
    if (showDatePicker.value) {
        event.preventDefault()
        event.stopPropagation()
        showDatePicker.value = false
        dateButton.value?.focus()
    } else if (open.value) {
        event.preventDefault()
        event.stopPropagation()
        open.value = false
        trigger.value?.focus()
    }
}

function choose(value: string): void {
    open.value = false
    showDatePicker.value = false
    screen.set(`listFilters.${props.filter.column}`, value)
    void screen.call('storeActiveListFilters')
}

function toggleDatePicker(): void {
    showDatePicker.value = !showDatePicker.value
    if (showDatePicker.value) {
        void nextTick(() => dateInput.value?.focus())
    }
}

function openDatePicker(): void {
    showDatePicker.value = true
    void nextTick(() => dateInput.value?.focus())
}

function cancelDate(): void {
    showDatePicker.value = false
    dateButton.value?.focus()
}

function applyDate(): void {
    if (customDate.value) {
        choose(customDate.value)
    }
}
</script>

<template>
    <div ref="root" :class="['relative', full ? 'w-full' : 'shrink-0']" @keydown.escape="onEscape">
        <button
            ref="trigger"
            type="button"
            :aria-expanded="open"
            aria-haspopup="true"
            :class="[
                filter.value !== '' ? 'border-brand-primary! border-solid! border-2!' : 'border border-dashed border-zinc-300',
                full ? 'w-full' : '',
                'flex items-center gap-1 rounded-md px-3 h-8 py-1 text-sm leading-[1.375rem] focus:outline-none focus:ring-2 focus:ring-brand-border whitespace-nowrap',
            ]"
            @click="
                open = !open;
                showDatePicker = false
            "
        >
            <span>{{ filter.label }}</span>
            <template v-if="filter.value !== ''">
                <span class="text-gray-400 mx-0.5">|</span>
                <span>{{ filter.valueLabel }}</span>
            </template>
            <ChevronDownIcon class="ml-1 size-3.5 text-gray-400" aria-hidden="true" />
        </button>

        <Teleport to="body">
            <Transition
                enter-active-class="transition ease-out duration-150"
                enter-from-class="opacity-0 scale-95"
                enter-to-class="opacity-100 scale-100"
                leave-active-class="transition ease-in duration-75"
                leave-from-class="opacity-100 scale-100"
                leave-to-class="opacity-0 scale-95"
            >
                <div
                    v-show="open"
                    ref="mainPanel"
                    :style="mainStyle"
                    class="z-50 w-48 origin-top-left rounded-md bg-white py-1 shadow-lg ring-1 ring-black/5 focus:outline-hidden"
                    @keydown.escape="onEscape"
                >
                    <button
                        v-for="option in filter.options"
                        :key="option.value"
                        type="button"
                        :class="[
                            'block w-full px-4 py-2 text-left text-sm',
                            filter.value === option.value ? 'bg-gray-100 font-medium' : 'text-gray-700 hover:bg-gray-50',
                            'focus:bg-gray-50 focus:outline-hidden',
                        ]"
                        @click="choose(option.value)"
                        @mouseenter="showDatePicker = false"
                    >
                        {{ option.label }}
                    </button>
                    <div class="border-t border-zinc-200 mt-1">
                        <button
                            ref="dateButton"
                            type="button"
                            :aria-expanded="showDatePicker"
                            aria-haspopup="true"
                            :class="[
                                'flex w-full items-center justify-between px-4 py-2 text-left text-sm',
                                filter.isCustomDate ? 'bg-gray-100 font-medium' : 'text-gray-700 hover:bg-gray-50',
                                'focus:bg-gray-50 focus:outline-hidden',
                            ]"
                            @mouseenter="showDatePicker = true"
                            @click="toggleDatePicker"
                            @keydown.right.prevent="openDatePicker"
                        >
                            <span>{{ __('Select date') }}</span>
                            <ChevronRightIcon class="size-3.5 text-gray-400" aria-hidden="true" />
                        </button>
                    </div>
                </div>
            </Transition>

            <Transition
                enter-active-class="transition ease-out duration-150"
                enter-from-class="opacity-0 scale-95"
                enter-to-class="opacity-100 scale-100"
                leave-active-class="transition ease-in duration-75"
                leave-from-class="opacity-100 scale-100"
                leave-to-class="opacity-0 scale-95"
            >
                <div
                    v-show="open && showDatePicker"
                    ref="datePanel"
                    :style="dateStyle"
                    class="z-50 ml-1 w-56 rounded-md bg-white p-4 shadow-lg ring-1 ring-black/5 focus:outline-hidden"
                    @keydown.escape="onEscape"
                >
                    <input
                        ref="dateInput"
                        v-model="customDate"
                        type="date"
                        :aria-label="__('Select date')"
                        class="w-full rounded-md border border-zinc-300 px-2 py-1.5 text-sm focus:outline-none focus:ring-2 focus:ring-brand-border"
                    />
                    <div class="mt-3 flex justify-end gap-2">
                        <button type="button" class="rounded-md px-3 py-1 text-sm text-gray-600 hover:bg-gray-100" @click="cancelDate">
                            {{ __('Cancel') }}
                        </button>
                        <button type="button" class="rounded-md bg-brand-primary px-3 py-1 text-sm text-brand-primary-text hover:opacity-90" @click="applyDate">
                            {{ __('Apply') }}
                        </button>
                    </div>
                </div>
            </Transition>
        </Teleport>
    </div>
</template>
