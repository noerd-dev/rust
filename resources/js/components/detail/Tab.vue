<script setup lang="ts">
import { computed } from 'vue'
import { Link } from '@inertiajs/vue3'
import { Square2StackIcon } from '@heroicons/vue/24/outline'
import { useModal } from '../../composables/useModal'
import { standalonePageChrome, usePageChrome } from '../../composables/usePageChrome'
import { __ } from '../../runtime/i18n'

/**
 * A panel switch (`tabNumber`), a navigation (`href`, optionally
 * `external`) or a modal target (`modalRoute` with `component` as fallback,
 * or `component` alone; with a URL it is a link for cmd/ctrl-click).
 */
const props = withDefaults(
    defineProps<{
        tabNumber?: number | null
        href?: string | null
        modalRoute?: string | null
        component?: string | null
        arguments?: Record<string, unknown>
        external?: boolean
        active?: boolean
    }>(),
    { tabNumber: null, href: null, modalRoute: null, component: null, arguments: () => ({}), external: false, active: false },
)

const page = usePageChrome() ?? standalonePageChrome()
const { modal, modalRoute } = useModal()

const opensAsModal = computed(() => !!props.modalRoute || !!props.component)
const selected = computed(() => props.tabNumber !== null && Number(page.currentTab.value) === props.tabNumber)
const hasError = computed(() => props.tabNumber !== null && page.errorTabs.value.includes(props.tabNumber))

function openModal(event: MouseEvent): void {
    if (event.metaKey || event.ctrlKey) {
        return
    }
    event.preventDefault()

    if (props.modalRoute) {
        modalRoute(props.modalRoute, props.arguments, { fallbackComponent: props.component })
    } else if (props.component) {
        modal(props.component, props.arguments)
    }
}
</script>

<template>
    <div v-if="tabNumber !== null" class="inline-flex">
        <button
            type="button"
            role="tab"
            :aria-selected="selected"
            class="mr-6 -mb-[1px] cursor-pointer border-b-2 border-transparent text-gray-600 hover:border-gray-500 focus:outline-none focus-visible:rounded-sm focus-visible:ring-2 focus-visible:ring-brand-border"
            :class="{ 'border-brand-primary! text-black!': selected }"
            @click="page.selectTab(tabNumber)"
        >
            <span class="group inline-flex items-center rounded-sm border-b-2 border-transparent p-0 py-3 text-sm">
                <slot />
                <span v-show="hasError" data-noerd-tab-error class="ml-1.5 inline-block h-2 w-2 shrink-0 rounded-full bg-red-600">
                    <span class="sr-only">{{ __('Contains errors') }}</span>
                </span>
            </span>
        </button>
    </div>
    <div v-else-if="opensAsModal" class="mr-6 -mb-[1px] inline-flex items-center border-b-2 border-transparent hover:border-gray-500">
        <component
            :is="href ? 'a' : 'button'"
            :href="href ?? undefined"
            :type="href ? undefined : 'button'"
            class="cursor-pointer text-gray-600 focus:outline-none focus-visible:rounded-sm focus-visible:ring-2 focus-visible:ring-brand-border"
            @click="openModal"
        >
            <span class="group inline-flex items-center rounded-sm border-b-2 border-transparent p-0 py-3 text-sm">
                <slot />
                <!-- A heroicon is a functional component without props: it passes on only
                     class and style, so the marker sits on a box-less wrapper. -->
                <span data-modal-tab-icon="true" class="contents"><Square2StackIcon class="ml-1 h-4 w-4 shrink-0 text-gray-400" /></span>
            </span>
        </component>
    </div>
    <div v-else-if="href" class="inline-flex">
        <a
            v-if="external"
            target="_blank"
            :href="href"
            class="mr-6 -mb-[1px] border-b-2 text-gray-600 hover:border-gray-500 focus:outline-none focus-visible:rounded-sm focus-visible:ring-2 focus-visible:ring-brand-border"
            :class="active ? 'border-brand-primary! text-black!' : 'border-transparent'"
        >
            <span class="group inline-flex items-center rounded-sm border-b-2 border-transparent p-0 py-3 text-sm"><slot /></span>
        </a>
        <Link
            v-else
            :href="href"
            class="mr-6 -mb-[1px] border-b-2 text-gray-600 hover:border-gray-500 focus:outline-none focus-visible:rounded-sm focus-visible:ring-2 focus-visible:ring-brand-border"
            :class="active ? 'border-brand-primary! text-black!' : 'border-transparent'"
        >
            <span class="group inline-flex items-center rounded-sm border-b-2 border-transparent p-0 py-3 text-sm"><slot /></span>
        </Link>
    </div>
</template>
