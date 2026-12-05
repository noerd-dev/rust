<script setup lang="ts">
import { useModal } from '../../composables/useModal'
import Icon from '../ui/Icon.vue'

/**
 * A tile that opens a route modal (component as
 * fallback) or an external link. rewriteUrl: false for cards that open a
 * FILTERED list — a reload of the plain list route would show it unfiltered.
 */
const props = withDefaults(
    defineProps<{
        title?: string
        route?: string | null
        component?: string | null
        rewriteUrl?: boolean
        arguments?: Record<string, unknown> | unknown[]
        external?: string | null
        image?: string | null
        heroicon?: string | null
        /** Formatted on the server (Noerd\Support\DashboardCardValue::format()), rendered as text. */
        value?: string | number | null
        background?: string | null
    }>(),
    { title: '', route: null, component: null, rewriteUrl: true, arguments: () => ({}), external: null, image: null, heroicon: null, value: null, background: null },
)

const { modal, modalRoute } = useModal()

function args(): Record<string, unknown> {
    return props.arguments && !Array.isArray(props.arguments) ? props.arguments : {}
}

function open(event: MouseEvent): void {
    if (props.external) return
    event.preventDefault()

    if (props.route) {
        modalRoute(props.route, args(), { fallbackComponent: props.component, ...(props.rewriteUrl ? {} : { rewriteUrl: false }) })
    } else if (props.component) {
        modal(props.component, args())
    }
}

</script>

<template>
    <a
        :href="external ?? '#/'"
        :target="external ? '_blank' : undefined"
        :class="background ?? 'bg-white'"
        class="mt-6 mr-6 flex h-36 w-36 items-center justify-center rounded-lg border border-gray-300 p-2 py-4 text-center text-sm hover:bg-gray-50"
        @click="open"
    >
        <div class="m-auto">
            <div class="inline-block">
                <img v-if="image" alt="" :src="image" class="mb-2 h-6 w-6" />
                <Icon v-if="heroicon" :name="heroicon" class="mb-2 h-6 w-6 text-gray-800" />
            </div>

            <div class="w-full text-gray-500">{{ title }}</div>

            <div v-if="value !== null && value !== undefined" class="text-2xl font-semibold">{{ value }}</div>
        </div>
    </a>
</template>
